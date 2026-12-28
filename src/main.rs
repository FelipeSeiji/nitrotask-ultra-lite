#![no_std]
#![no_main]
mod batch;
use core::arch::{asm, global_asm};
global_asm!(".global _start", "_start:", "mov rdi,rsp", "call start");
#[panic_handler]
fn panic(_: &core::panic::PanicInfo) -> ! {
    exit(2)
}
fn sys(n: usize, a: usize, b: usize, c: usize, d: usize) -> usize {
    unsafe {
        let r;
        asm!("syscall",inlateout("rax") n=>r,in("rdi")a,in("rsi")b,in("rdx")c,in("r10")d,lateout("rcx")_,lateout("r11")_,options(nostack));
        r
    }
}
fn exit(n: usize) -> ! {
    sys(60, n, 0, 0, 0);
    loop {}
}
#[no_mangle]
unsafe extern "C" fn memcpy(p: usize, q: usize, n: usize) -> usize {
    asm!("rep movsb",inout("rdi")p=>_,inout("rsi")q=>_,inout("rcx")n=>_);
    p
}
#[no_mangle]
unsafe extern "C" fn memset(p: usize, q: usize, n: usize) -> usize {
    asm!("rep stosb",inout("rdi")p=>_,in("rax")q,inout("rcx")n=>_);
    p
}
#[no_mangle]
unsafe extern "C" fn memmove(p: usize, q: usize, n: usize) -> usize {
    if p <= q || n == 0 {
        memcpy(p, q, n)
    } else {
        asm!("std","rep movsb","cld",inout("rdi")p+n-1=>_,inout("rsi")q+n-1=>_,inout("rcx")n=>_);
        p
    }
}
fn send(fd: usize, mut s: &[u8]) {
    while !s.is_empty() {
        let n = sys(1, fd, s.as_ptr() as _, s.len(), 0);
        if n == 0 || n > s.len() {
            exit(1)
        }
        s = &s[n..]
    }
}
fn fail(s: &[u8]) -> ! {
    send(2, s);
    exit(1)
}
fn close(fd: usize) {
    sys(3, fd, 0, 0, 0);
}
fn open(s: &[u8]) -> usize {
    sys(2, s.as_ptr() as _, 0, 0, 0)
}
fn load<'a>(s: &[u8], buf: &'a mut [u8]) -> &'a [u8] {
    let fd = open(s);
    let n = sys(0, fd, buf.as_mut_ptr() as _, buf.len(), 0);
    close(fd);
    buf.get(..n).unwrap_or_default()
}
fn now() -> usize {
    let mut t = [0usize; 2];
    sys(228, 1, t.as_mut_ptr() as _, 0, 0);
    t[0] * 1000 + t[1] / 1000000
}
struct Text([u8; 160], usize);
fn txt(s: &[u8]) -> Text {
    let mut t = Text([0; 160], 0);
    t.add(s);
    t
}
impl Text {
    fn add(&mut self, s: &[u8]) -> &mut Self {
        let n = s.len().min(160 - self.1);
        self.0[self.1..self.1 + n].copy_from_slice(&s[..n]);
        self.1 += n;
        self
    }
    fn num(&mut self, mut v: usize) -> &mut Self {
        let mut b = [0; 20];
        let mut i = 20;
        loop {
            i -= 1;
            b[i] = 48 + (v % 10) as u8;
            v /= 10;
            if v == 0 {
                break;
            }
        }
        self.add(&b[i..])
    }
    fn dec(&mut self, v: usize) -> &mut Self {
        self.num(v / 10).add(b".").num(v % 10)
    }
    fn s(&self) -> &[u8] {
        &self.0[..self.1]
    }
}
fn number(s: &[u8]) -> usize {
    s.iter()
        .take_while(|b| b.is_ascii_digit())
        .fold(0usize, |n, b| {
            n.wrapping_mul(10).wrapping_add((b - 48) as usize)
        })
}
type Id = (u32, usize);
#[derive(Clone, Copy, Default)]
struct Task {
    start: usize,
    ticks: usize,
    name: [u8; 16],
    pid: u32,
    rss: u32,
    cpu: u16,
    state: u8,
}
impl Task {
    fn id(&self) -> Id {
        (self.pid, self.start)
    }
    fn name(&self) -> &[u8] {
        self.name.split(|b| *b == 0).next().unwrap()
    }
}
fn task(pid: u32) -> Option<Task> {
    let mut buf = [0; 1024];
    let s = load(txt(b"/proc/").num(pid as _).add(b"/stat\0").s(), &mut buf);
    let l = s.iter().position(|b| *b == 40)? + 1;
    let r = s.iter().rposition(|b| *b == 41)?;
    let mut t = Task {
        pid,
        ..Task::default()
    };
    let name = s.get(l..r)?;
    let mut i = 0;
    for c in core::str::from_utf8(name).unwrap_or("?").chars().take(15) {
        t.name[i] = u8::try_from(c).unwrap_or(63).max(32);
        i += 1
    }
    let mut fields = s.get(r + 2..)?.split(|b| *b == 32);
    t.state = *fields.next()?.first()?;
    t.ticks = number(fields.nth(10)?) + number(fields.next()?);
    t.start = number(fields.nth(6)?);
    t.rss = number(fields.nth(1)?) as u32;
    Some(t)
}
fn signal(id: Id, s: usize) -> Text {
    let pid = id.0 as usize;
    if pid <= 1 || pid == sys(39, 0, 0, 0, 0) {
        return txt(b"Processo protegido");
    }
    let fd = sys(434, pid, 0, 0, 0);
    let mut st = [0u32; 40];
    let path = txt_path(pid);
    let ok = fd < isize::MAX as usize
        && sys(4, path.0.as_ptr() as _, st.as_mut_ptr() as _, 0, 0) == 0
        && st[7] as usize == sys(102, 0, 0, 0, 0)
        && task(id.0).map(|t| t.id()) == Some(id)
        && sys(424, fd, s, 0, 0) == 0;
    close(fd);
    if ok {
        let mut t = txt(b"Sinal enviado ao PID ");
        t.num(pid);
        t
    } else {
        txt(b"Falha: processo ausente ou sem permissao")
    }
}
fn txt_path(pid: usize) -> Text {
    let mut p = txt(b"/proc/");
    p.num(pid).add(b"/stat\0");
    p
}
fn pct(a: usize, b: usize) -> usize {
    (a.min(b) * 1000 + b / 2) / b.max(1)
}
struct Stats {
    total: usize,
    idle: usize,
    mem: usize,
    used: usize,
    hist: [[u16; 2]; 60],
    n: usize,
}
const MAX: usize = 65536;
static mut TASKS: [Task; MAX] = [Task {
    pid: 0,
    ticks: 0,
    start: 0,
    name: [0; 16],
    rss: 0,
    cpu: 0,
    state: 0,
}; MAX];
static mut INDEX: [u16; MAX] = [0; MAX];
impl Stats {
    fn sample(&mut self, ts: &mut [Task]) {
        let mut buf = [0; 2048];
        let mut total = 0;
        let mut idle = 0;
        for (i, f) in load(b"/proc/stat\0", &mut buf)
            .split(|b| *b == 32)
            .filter(|f| !f.is_empty())
            .skip(1)
            .take(8)
            .enumerate()
        {
            total += number(f);
            if i == 3 || i == 4 {
                idle += number(f)
            }
        }
        let delta = if self.total == 0 {
            0
        } else {
            total.saturating_sub(self.total)
        };
        let cpu = pct(delta.saturating_sub(idle.saturating_sub(self.idle)), delta);
        self.total = total;
        self.idle = idle;
        for l in load(b"/proc/meminfo\0", &mut buf).split(|b| *b == 10) {
            let n = number(&l[l.iter().position(u8::is_ascii_digit).unwrap_or(l.len())..]);
            if l.starts_with(b"MemTotal:") {
                self.mem = n
            }
            if l.starts_with(b"MemAvailable:") {
                self.used = self.mem.saturating_sub(n);
                break;
            }
        }
        self.hist.copy_within(1.., 0);
        self.hist[59] = [cpu as _, pct(self.used, self.mem) as _];
        let fd = open(b"/proc\0");
        let mut k = 0;
        loop {
            let n = sys(217, fd, buf.as_mut_ptr() as _, buf.len(), 0);
            if n == 0 || n > buf.len() {
                break;
            }
            let mut j = 0;
            while j < n {
                let pid = number(&buf[j + 19..]) as u32;
                j += u16at(&buf, j + 16) as usize;
                if pid == 0 {
                    continue;
                }
                if let Some(mut t) = task(pid) {
                    if k == MAX {
                        fail(b"Limite de processos excedido\n")
                    }
                    if let Some(pos) = ts[k..self.n].iter().position(|p| p.id() == t.id()) {
                        ts.swap(k, k + pos);
                        t.cpu = pct(t.ticks.saturating_sub(ts[k].ticks), delta) as _
                    } else {
                        if self.n < MAX {
                            ts.swap(k, self.n);
                            self.n += 1
                        }
                    }
                    ts[k] = t;
                    k += 1
                }
            }
        }
        close(fd);
        self.n = k
    }
}
fn u16at(b: &[u8], i: usize) -> u16 {
    u16::from_le_bytes([b[i], b[i + 1]])
}
mod x;
const FG: u32 = 0xe9eff8;
const DIM: u32 = 0x9dabbe;
const GREEN: u32 = 0x56e5bc;
const BLUE: u32 = 0x86acff;
const PANEL: u32 = 0x192334;
const BG: u32 = 0x101724;
const RED: u32 = 0xff9696;
unsafe fn arg<'a>(p: *const u8) -> &'a [u8] {
    let mut n = 0;
    while p.add(n).read_volatile() != 0 {
        n += 1
    }
    core::slice::from_raw_parts(p, n)
}
#[no_mangle]
unsafe fn start(stack: *const usize) -> ! {
    let mut env = stack.add(*stack + 2);
    let (mut display, mut auth, mut home) = (&[][..], &[][..], &[][..]);
    while *env != 0 {
        let s = arg(*env as _);
        if let Some(v) = s.strip_prefix(b"DISPLAY=") {
            display = v
        }
        if let Some(v) = s.strip_prefix(b"XAUTHORITY=") {
            auth = v
        }
        if let Some(v) = s.strip_prefix(b"HOME=") {
            home = v
        }
        env = env.add(1)
    }
    let snapshot = *stack > 1 && arg(*stack.add(2) as _) == b"--snapshot";
    let ts = &mut *(&raw mut TASKS);
    let index = &mut *(&raw mut INDEX);
    let mut a = Stats {
        total: 0,
        idle: 0,
        mem: 0,
        used: 0,
        hist: [[0; 2]; 60],
        n: 0,
    };
    a.sample(ts);
    let mut next = now() + 1000;
    let mut file = txt(if auth.is_empty() { home } else { auth });
    if auth.is_empty() {
        file.add(b"/.Xauthority");
    }
    file.0[159] = 0;
    let mut c = if snapshot {
        sys(7, 0, 0, 500, 0);
        a.sample(ts);
        None
    } else {
        Some(x::X::open(display, &file.0))
    };
    let mut panel = false;
    let mut gpu = txt(b"F3   Consultar GPU NVIDIA");
    let mut last = [0usize; 4];
    let mut stamp = 0usize;
    let mut rates = [0usize; 4];
    let (mut w, mut h) = (840i32, 640i32);
    let (mut query, mut offset, mut sort, mut desc, mut selected, mut confirm, mut msg) = (
        txt(b""),
        0usize,
        if snapshot { 4 } else { 3 },
        true,
        None,
        false,
        txt(b""),
    );
    let mut last_input = now();
    let mut interval = 1000;
    loop {
        if now() >= next {
            a.sample(ts);
            // Reuse the existing measurements. Keep interactive refresh fast.
            let busy =
                a.hist[59][0] >= 850 || (a.mem > 0 && a.mem.saturating_sub(a.used) < 256 * 1024);
            interval = if now().saturating_sub(last_input) < 3000 {
                1000
            } else if busy {
                3000
            } else {
                2000
            };
            next = now() + interval
        }
        let rows = ((h - 234) / 28).max(1) as usize;
        let cols = [22, w - 478, w - 365, w - 260, w - 152];
        let mut n = 0;
        for (i, t) in ts[..a.n].iter().enumerate() {
            let matches = |s: &[u8]| {
                s.windows(query.1.max(1))
                    .any(|p| p.eq_ignore_ascii_case(query.s()))
            };
            if query.1 == 0 || matches(t.name()) || matches(txt(b"").num(t.pid as _).s()) {
                let mut j = n;
                while j > 0 {
                    let b = &ts[index[j - 1] as usize];
                    let ord = match sort {
                        0 => t.name.cmp(&b.name),
                        1 => t.pid.cmp(&b.pid),
                        2 => t.state.cmp(&b.state),
                        3 => t.cpu.cmp(&b.cpu),
                        _ => t.rss.cmp(&b.rss),
                    }
                    .then(t.rss.cmp(&b.rss))
                    .then(t.pid.cmp(&b.pid));
                    if ord.is_gt() != desc {
                        break;
                    }
                    index[j] = index[j - 1];
                    j -= 1
                }
                index[j] = i as u16;
                n += 1
            }
        }
        let list = &index[..n];
        let Some(c) = c.as_mut() else {
            send(
                1,
                txt(b"")
                    .num(n)
                    .add(b" processos | CPU ")
                    .dec(a.hist[59][0] as _)
                    .add(b"% | RAM ")
                    .num(a.used / 1024)
                    .add(b" MiB\n")
                    .s(),
            );
            for i in list.iter().take(15) {
                let t = &ts[*i as usize];
                send(
                    1,
                    txt(b"")
                        .num(t.pid as _)
                        .add(b"  ")
                        .dec(t.cpu as _)
                        .add(b"%  ")
                        .num(t.rss as usize / 256)
                        .add(b" MiB  ")
                        .add(t.name())
                        .add(b"\n")
                        .s(),
                )
            }
            exit(0)
        };
        offset = offset.min(n.saturating_sub(rows));
        let chosen = list
            .iter()
            .map(|i| &ts[*i as usize])
            .find(|t| Some(t.id()) == selected);
        if chosen.is_none() {
            selected = None;
            confirm = false
        }
        c.begin(w, h);
        c.rect(0, 0, w, h, BG);
        c.label(20, 32, 21, FG, b"NitroTask");
        c.label(146, 31, 12, GREEN, b"ULTRA LITE");
        c.label(
            w - 190,
            30,
            13,
            DIM,
            txt(b"")
                .num(a.n)
                .add(b" processos / ")
                .num(interval / 1000)
                .add(b" s")
                .s(),
        );
        for j in 0..2 {
            let x = 16 + j as i32 * (w / 2);
            let k = [GREEN, BLUE][j];
            c.rect(x, 48, w / 2 - 24, 60, PANEL);
            c.label(
                x + 12,
                74,
                17,
                k,
                txt([b"CPU   ", b"RAM   "][j])
                    .dec(a.hist[59][j] as _)
                    .add(b"%")
                    .s(),
            );
            if j == 0 {
                c.label(x + 12, 95, 12, DIM, b"60 amostras")
            } else {
                c.label(
                    x + 12,
                    95,
                    12,
                    DIM,
                    txt(b"")
                        .dec(a.used * 10 / 1048576)
                        .add(b" / ")
                        .dec(a.mem * 10 / 1048576)
                        .add(b" GiB")
                        .s(),
                )
            }
            let step = ((w / 2 - 172) / 60).clamp(1, 7);
            for (i, p) in a.hist.iter().rev().enumerate() {
                let height = p[j] as i32 * 44 / 1000;
                c.rect(
                    x + w / 2 - 34 - step * (i as i32 + 1),
                    100 - height,
                    (step - 1).max(1),
                    height + 1,
                    k,
                )
            }
        }
        c.rect(16, 118, w - 32, 32, PANEL);
        if query.1 == 0 {
            c.label(26, 139, 14, DIM, b"Digite para buscar por nome ou PID")
        } else {
            c.label(
                26,
                139,
                14,
                FG,
                txt(b"Busca    ").add(query.s()).add(b" |").s(),
            )
        }
        c.label(
            w - 222,
            139,
            12,
            DIM,
            txt(b"").num(n).add(b" itens / Esc limpa").s(),
        );
        for (i, title) in ["Processo", "PID", "Estado", "CPU %", "RAM (MiB)"]
            .iter()
            .enumerate()
        {
            c.label(
                cols[i],
                174,
                13,
                if i == sort { GREEN } else { DIM },
                txt(title.as_bytes())
                    .add(if i != sort {
                        b""
                    } else if desc {
                        b" v"
                    } else {
                        b" ^"
                    })
                    .s(),
            )
        }
        for (i, id) in list.iter().skip(offset).take(rows).enumerate() {
            let t = &ts[*id as usize];
            let y = 184 + 28 * i as i32;
            if selected == Some(t.id()) {
                c.rect(16, y, w - 32, 28, 0x274255);
                c.rect(16, y, 3, 28, GREEN)
            } else if i % 2 == 0 {
                c.rect(16, y, w - 32, 28, PANEL)
            }
            let state = match t.state {
                b'R' => "Ativo",
                b'S' => "Espera",
                b'I' => "Ocioso",
                b'T' | b't' => "Pausado",
                b'Z' => "Zumbi",
                b'D' => "E/S",
                _ => "Outro",
            };
            c.label(22, y + 19, 14, FG, t.name());
            c.label(cols[1], y + 19, 14, FG, txt(b"").num(t.pid as _).s());
            c.label(cols[2], y + 19, 14, FG, state.as_bytes());
            c.label(cols[3], y + 19, 14, GREEN, txt(b"").dec(t.cpu as _).s());
            c.label(
                cols[4],
                y + 19,
                14,
                BLUE,
                txt(b"").dec((t.rss as usize * 10 + 128) / 256).s(),
            )
        }
        if n == 0 {
            c.label(24, 212, 14, DIM, b"Nenhum processo encontrado")
        }
        if n > rows {
            let size = h - 236;
            c.rect(
                w - 10,
                184 + size * offset as i32 / n as i32,
                4,
                (size * rows as i32 / n as i32).max(4),
                DIM,
            )
        }
        c.rect(0, h - 48, w, 48, PANEL);
        if let Some(t) = chosen {
            c.label(
                22,
                h - 19,
                14,
                FG,
                txt(if confirm { b"Encerrar " } else { b"" })
                    .add(t.name())
                    .add(b" / PID ")
                    .num(t.pid as _)
                    .s(),
            )
        } else {
            c.label(
                22,
                h - 19,
                14,
                FG,
                if msg.1 == 0 {
                    b"Selecione um processo"
                } else {
                    msg.s()
                },
            )
        }
        let paused = chosen.is_some_and(|t| matches!(t.state, b'T' | b't'));
        for (x, title, k) in [
            (
                w - 250,
                if confirm {
                    "Cancelar"
                } else if paused {
                    "Retomar"
                } else {
                    "Pausar"
                },
                GREEN,
            ),
            (w - 130, if confirm { "Confirmar" } else { "Encerrar" }, RED),
        ] {
            c.rect(x, h - 39, 112, 30, 0x273449);
            c.label(
                x + 19,
                h - 19,
                14,
                if chosen.is_some() { k } else { DIM },
                title.as_bytes(),
            )
        }
        c.label(
            270,
            31,
            13,
            BLUE,
            if panel {
                b"F2 Processos"
            } else {
                b"F2 Recursos"
            },
        );
        if panel {
            let time = now();
            if time - stamp >= 1000 {
                let curr = counters();
                for i in 0..4 {
                    rates[i] = if stamp == 0 {
                        0
                    } else {
                        curr[i].saturating_sub(last[i]) * 1000 / (time - stamp) / 1024
                    };
                }
                stamp = time;
                last = curr;
            }
            resources(c, w, h, rates);
            c.label(24, h - 12, 13, GREEN, gpu.s());
        }
        let Some(event) = c.finish(w, h, next) else {
            continue;
        };
        if matches!(event[0], 2 | 4 | 19) {
            last_input = now();
            interval = 1000;
            next = next.min(last_input + 1000);
        }
        let coord = |i: usize| u16::from_le_bytes([event[i], event[i + 1]]) as i32;
        if (event[0] == 2 && c.key(&event) == 0xffbf)
            || (event[0] == 4 && (260..390).contains(&coord(24)) && coord(26) < 46)
        {
            panel = !panel;
            stamp = 0;
            selected = None;
            confirm = false;
            continue;
        }
        if panel && event[0] != 22 {
            if event[0] == 2 && c.key(&event) == 0xffc0 {
                gpu = gpu_snapshot(stack.add(*stack + 2));
            }
            if event[0] == 2 && c.key(&event) == 0xff1b {
                panel = false;
            }
            continue;
        }
        match event[0] {
            22 => {
                w = coord(20);
                h = coord(22)
            }
            2 => {
                let key = c.key(&event);
                let b = [key as u8];
                let n = (key < 128) as i32;
                confirm = false;
                match key {
                    0xff1b => {
                        query.1 = 0;
                        selected = None;
                        msg.1 = 0
                    }
                    0xff08 => {
                        query.1 = query.1.saturating_sub(1);
                    }
                    0xff55 => {
                        offset = offset.saturating_sub(rows);
                        continue;
                    }
                    0xff56 => {
                        offset += rows;
                        continue;
                    }
                    _ => {
                        if n == 1 && (32..127).contains(&b[0]) && query.1 < 32 {
                            query.add(&b);
                        }
                    }
                }
                offset = 0
            }
            4 => {
                let (x, y) = (coord(24), coord(26));
                match event[1] {
                    4 => offset = offset.saturating_sub(3),
                    5 => offset += 3,
                    1 => {
                        if y >= h - 48 {
                            if let Some(id) = selected {
                                if (h - 39..h - 9).contains(&y) {
                                    let left = (w - 250..w - 138).contains(&x);
                                    let right = (w - 130..w - 18).contains(&x);
                                    if left && confirm {
                                        confirm = false
                                    } else if right && !confirm {
                                        confirm = true
                                    } else if left || right {
                                        msg = signal(
                                            id,
                                            if right {
                                                15
                                            } else if paused {
                                                18
                                            } else {
                                                19
                                            },
                                        );
                                        selected = None;
                                        confirm = false;
                                        next = now()
                                    }
                                }
                            }
                        } else if y >= 184 {
                            selected = list
                                .get(offset + ((y - 184) / 28) as usize)
                                .map(|t| ts[*t as usize].id());
                            confirm = false;
                            msg.1 = 0
                        } else if y >= 150 {
                            let col = cols.iter().rposition(|v| x >= *v - 6).unwrap_or(0);
                            desc = if col == sort { !desc } else { col >= 3 };
                            sort = col;
                            offset = 0
                        }
                    }
                    _ => {}
                }
            }
            _ => {}
        }
    }
}
#[no_mangle]
unsafe extern "C" fn memcmp(a: *const u8, b: *const u8, n: usize) -> i32 {
    for i in 0..n {
        let d = a.add(i).read_volatile() as i32 - b.add(i).read_volatile() as i32;
        if d != 0 {
            return d;
        }
    }
    0
}
global_asm!(".global bcmp", "bcmp=memcmp");

fn counters() -> [usize; 4] {
    let mut buf = [0; 16384];
    let mut total = [0; 4];
    for row in load(b"/proc/net/dev\0", &mut buf).split(|&b| b == 10) {
        if let Some(i) = row.iter().position(|&b| b == 58) {
            if row[..i].ends_with(b"lo") {
                continue;
            }
            let mut fields = row[i + 1..]
                .split(|b| b.is_ascii_whitespace())
                .filter(|v| !v.is_empty());
            total[0] += number(fields.next().unwrap_or_default());
            total[1] += number(fields.nth(7).unwrap_or_default());
        }
    }
    for row in load(b"/proc/diskstats\0", &mut buf).split(|&b| b == 10) {
        let mut fields = row
            .split(|b| b.is_ascii_whitespace())
            .filter(|v| !v.is_empty());
        let dev = fields.nth(2).unwrap_or_default();
        if !(dev.starts_with(b"nvme") && !dev.contains(&b'p')
            || (dev.starts_with(b"sd") || dev.starts_with(b"vd"))
                && dev.last().is_some_and(u8::is_ascii_alphabetic))
        {
            continue;
        }
        total[2] += number(fields.nth(2).unwrap_or_default()) * 512;
        total[3] += number(fields.nth(3).unwrap_or_default()) * 512;
    }
    total
}
fn resources(c: &mut x::X, w: i32, h: i32, rates: [usize; 4]) {
    c.rect(0, 112, w, h - 112, BG);
    for i in 0..2 {
        let mut line = txt(if i == 0 {
            b"Rede   entrada / saida    "
        } else {
            b"Disco   leitura / escrita    "
        });
        line.num(rates[2 * i])
            .add(b" / ")
            .num(rates[2 * i + 1])
            .add(b" KiB/s");
        c.label(24, 149 + i as i32 * 30, 15, GREEN, line.s());
    }
    let mut fs = [0usize; 16];
    if sys(137, c"/".as_ptr() as _, fs.as_mut_ptr() as _, 0, 0) == 0 {
        c.label(
            24,
            210,
            15,
            FG,
            txt(b"Espaco livre em /   ")
                .dec(fs[4] * fs[1] * 10 / (1 << 30))
                .add(b" GiB")
                .s(),
        );
    }
    let mut y = 250;
    let mut b = [0u8; 64];
    for i in 0..24 {
        let mut dir = txt(b"/sys/class/hwmon/hwmon");
        dir.num(i);
        let val = load(txt(dir.s()).add(b"/temp1_input\0").s(), &mut b);
        if val.is_empty() {
            continue;
        }
        let temp = number(val);
        let name = load(txt(dir.s()).add(b"/name\0").s(), &mut b).trim_ascii();
        if y < h - 30 {
            c.label(
                24,
                y,
                14,
                BLUE,
                txt(name).add(b"   ").dec(temp / 100).add(b" C").s(),
            );
            y += 24;
        }
    }
}

// Explicit request only. Never wake a discrete GPU during normal sampling.
fn gpu_snapshot(env: *const usize) -> Text {
    let mut pipe = [0i32; 2];
    let mut result = txt(b"F3   GPU indisponivel");
    if sys(293, pipe.as_mut_ptr() as _, 0x80000, 0, 0) != 0 {
        return result;
    }
    let (rd, wr) = (pipe[0] as usize, pipe[1] as usize);
    let pid = sys(57, 0, 0, 0, 0);
    if pid == 0 {
        close(rd);
        sys(33, wr, 1, 0, 0);
        let cmd = c"/usr/bin/nvidia-smi".as_ptr();
        let args = [
            cmd,
            c"--query-gpu=name,utilization.gpu,memory.used,temperature.gpu".as_ptr(),
            c"--format=csv,noheader".as_ptr(),
            core::ptr::null(),
        ];
        sys(59, cmd as _, args.as_ptr() as _, env as _, 0);
        exit(1)
    }
    close(wr);
    if pid <= i32::MAX as usize {
        let mut poll = [rd as u32, 1];
        if sys(7, poll.as_mut_ptr() as _, 1, 1500, 0) == 1 {
            let mut buf = [0u8; 128];
            let n = sys(0, rd, buf.as_mut_ptr() as _, buf.len(), 0);
            if n > 0 && n <= buf.len() {
                result = txt(b"F3   ");
                result
                    .add(buf[..n].split(|&b| b == 10).next().unwrap_or_default())
                    .add(b" C");
            }
        } else {
            sys(62, pid, 9, 0, 0);
        }
        close(rd);
        sys(61, pid, 0, 0, 0);
    } else {
        close(rd)
    }
    result
}
