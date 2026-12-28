use super::*;
pub struct X {
    fd: usize,
    win: u32,
    depth: u8,
    quit: u32,
    buf: [u8; 1024],
    n: usize,
    keys: [u32; 512],
}
fn word(x: i32, y: i32) -> u32 {
    x as u16 as u32 | ((y as u32) << 16)
}
fn get(b: &[u8], i: usize) -> u32 {
    u32::from_le_bytes(b[i..i + 4].try_into().unwrap())
}
impl X {
    fn flush(&mut self) {
        send(self.fd, &self.buf[..self.n]);
        self.n = 0
    }
    fn req(&mut self, op: u8, arg: u8, data: &[u32], extra: &[u8]) {
        let len = 1 + data.len() + extra.len().div_ceil(4);
        if self.n + 4 * len > self.buf.len() {
            self.flush()
        }
        let b = &mut self.buf[self.n..self.n + 4 * len];
        b.fill(0);
        self.n += 4 * len;
        b[..4].copy_from_slice(&[op, arg, len as u8, (len >> 8) as u8]);
        for (i, v) in data.iter().enumerate() {
            b[i * 4 + 4..i * 4 + 8].copy_from_slice(&v.to_le_bytes())
        }
        let i = 4 + data.len() * 4;
        b[i..i + extra.len()].copy_from_slice(extra)
    }
    fn read(&mut self, mut b: &mut [u8]) {
        self.flush();
        while !b.is_empty() {
            let n = sys(0, self.fd, b.as_mut_ptr() as _, b.len(), 0);
            if n == 0 || n > b.len() {
                fail(b"X11 desconectado\n")
            }
            b = &mut b[n..]
        }
    }
    fn skip(&mut self, mut n: usize) {
        while n > 0 {
            let k = n.min(256);
            self.read(&mut [0; 256][..k]);
            n -= k
        }
    }
    fn atom(&mut self, s: &[u8]) -> u32 {
        self.req(16, 0, &[s.len() as _], s);
        let mut b = [0; 32];
        self.read(&mut b);
        get(&b, 8)
    }
    pub fn open(display: &[u8], auth: &[u8]) -> Self {
        let Some(d) = display.strip_prefix(b":") else {
            fail(b"Requer X11 local\n")
        };
        let d = d.split(|b| *b == 46).next().unwrap();
        let fd = sys(41, 1, 1, 0, 0);
        let mut path = txt(b"\x01\0/tmp/.X11-unix/X");
        path.add(d);
        if sys(42, fd, path.0.as_ptr() as _, path.1 + 1, 0) != 0 {
            fail(b"Falha no X11\n")
        }
        let mut x = X {
            fd,
            win: 0,
            depth: 0,
            quit: 0,
            buf: [0; 1024],
            n: 0,
            keys: [0; 512],
        };
        let mut buf = [0; 2048];
        let mut s = load(auth, &mut buf);
        let mut cookie = &[][..];
        while s.len() >= 2 {
            s = &s[2..];
            let mut field = || {
                if s.len() < 2 {
                    return &[][..];
                }
                let n = u16::from_be_bytes([s[0], s[1]]) as usize;
                let f = s.get(2..2 + n).unwrap_or_default();
                s = s.get(2 + n..).unwrap_or_default();
                f
            };
            field();
            let num = field();
            let name = field();
            let key = field();
            if num == d && name == b"MIT-MAGIC-COOKIE-1" && key.len() == 16 {
                cookie = key;
                break;
            }
        }
        let mut hello = [0; 48];
        hello[0] = 108;
        hello[2] = 11;
        let n = if cookie.is_empty() {
            12
        } else {
            hello[6] = 18;
            hello[8] = 16;
            hello[12..30].copy_from_slice(b"MIT-MAGIC-COOKIE-1");
            hello[32..].copy_from_slice(cookie);
            48
        };
        send(fd, &hello[..n]);
        let mut b = [0; 40];
        x.read(&mut b[..8]);
        if b[0] != 1 {
            fail(b"Autenticacao X11 recusada\n")
        }
        let left = u16at(&b, 6) as usize * 4;
        x.read(&mut b[..32]);
        let w = get(&b, 4);
        x.win = w;
        let skip = (u16at(&b, 16) as usize + 3) & !3;
        let skip = skip + b[21] as usize * 8;
        x.skip(skip);
        x.read(&mut b);
        x.depth = b[38];
        let root = get(&b, 0);
        x.skip(left - 72 - skip);
        let protocols = x.atom(b"WM_PROTOCOLS");
        x.quit = x.atom(b"WM_DELETE_WINDOW");
        x.req(101, 0, &[8 + 248 * 256], &[]);
        x.read(&mut b[..32]);
        let stride = b[1] as usize * 4;
        if b[0] != 1 || stride < 4 || stride > 1024 {
            exit(1)
        }
        for i in 8..256 {
            x.read(&mut buf[..stride]);
            x.keys[i] = get(&buf, 0);
            x.keys[i + 256] = if stride >= 8 && get(&buf, 4) != 0 {
                get(&buf, 4)
            } else {
                x.keys[i]
            }
        }
        x.req(
            1,
            0,
            &[
                w,
                root,
                0,
                word(840, 640),
                65536,
                0,
                2050,
                BG,
                1 | 4 | 32768 | 131072,
            ],
            &[],
        );
        let title = b"NitroTask Ultra Lite";
        x.req(18, 0, &[w, 39, 31, 8, title.len() as _], title);
        x.req(18, 0, &[w, protocols, 4, 32, 1, x.quit], &[]);
        x.req(45, 0, &[w + 1, 4], b"8x13");
        x.req(45, 0, &[w + 2, 8], b"9x15bold");
        x.req(55, 0, &[w + 3, w, 65536, 0], &[]);
        x.req(8, 0, &[w], &[]);
        x
    }
    pub fn begin(&mut self, w: i32, h: i32) {
        self.req(53, self.depth, &[self.win + 4, self.win, word(w, h)], &[])
    }
    pub fn rect(&mut self, x: i32, y: i32, w: i32, h: i32, k: u32) {
        if w <= 0 || h <= 0 {
            return;
        }
        let a = self.win;
        self.req(56, 0, &[a + 3, 4, k], &[]);
        self.req(70, 0, &[a + 4, a + 3, word(x, y), word(w, h)], &[])
    }
    pub fn label(&mut self, x: i32, y: i32, z: i32, k: u32, s: &[u8]) {
        let a = self.win;
        self.req(56, 0, &[a + 3, 16388, k, a + 1 + (z >= 16) as u32], &[]);
        let mut b = [0; 162];
        b[0] = s.len() as u8;
        b[2..2 + s.len()].copy_from_slice(s);
        self.req(74, 0, &[a + 4, a + 3, word(x, y)], &b[..2 + s.len()])
    }
    pub fn key(&self, e: &[u8]) -> u32 {
        self.keys[e[1] as usize + 256 * (e[28] as usize & 1)]
    }
    pub fn finish(&mut self, w: i32, h: i32, next: usize) -> Option<[u8; 32]> {
        let a = self.win;
        self.req(62, 0, &[a + 4, a, a + 3, 0, 0, word(w, h)], &[]);
        self.req(54, 0, &[a + 4], &[]);
        self.flush();
        let mut hidden = false;
        let mut resize = None;
        loop {
            let mut f = [self.fd as u32, 1];
            if sys(
                7,
                f.as_mut_ptr() as _,
                1,
                if hidden {
                    usize::MAX
                } else {
                    next.saturating_sub(now())
                },
                0,
            ) == 0
            {
                return None;
            }
            let mut e = [0; 32];
            self.read(&mut e);
            if !hidden && matches!(e[0], 12 | 22) {
                batch::damage(self.fd, &mut e, 192);
            }
            match e[0] {
                0 => fail(b"Erro X11: confira fontes 8x13 e 9x15bold\n"),
                161 if get(&e, 12) == self.quit => exit(0),
                // X11 UnmapNotify/MapNotify. Keep WM_CLOSE responsive while asleep.
                18 => hidden = true,
                19 if hidden => return Some(resize.unwrap_or(e)),
                22 if hidden => resize = Some(e),
                12 if e[16] != 0 || e[17] != 0 => (),
                2 | 4 | 12 | 22 if !hidden => return Some(e),
                _ => (),
            }
        }
    }
}
