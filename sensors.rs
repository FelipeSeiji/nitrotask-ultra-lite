use std::{
    collections::HashMap,
    ffi::{c_char, c_void, CString},
    fs,
    path::{Path, PathBuf},
    process::Command,
    time::{Duration, Instant},
};
fn read(p: impl AsRef<Path>) -> String {
    fs::read_to_string(p).unwrap_or_default().trim().into()
}
fn paths(p: impl AsRef<Path>) -> Vec<PathBuf> {
    let mut v: Vec<_> = fs::read_dir(p)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .collect();
    v.sort();
    v
}
type Ptr = *mut c_void;
#[derive(Default)]
struct Panel {
    prev: HashMap<(PathBuf, usize), (Instant, u64)>,
    label: Ptr,
}
impl Panel {
    fn sample(&mut self) -> String {
        let now = Instant::now();
        let mut out = vec![];
        for (dir, title) in [
            ("/sys/class/net", "REDE   •   entrada / saída"),
            ("/sys/block", "DISCO   •   leitura / gravação"),
        ] {
            out.push(title.into());
            for p in paths(dir) {
                let name = p.file_name().unwrap().to_string_lossy();
                let bytes = if dir.ends_with("net") {
                    if name == "lo" {
                        continue;
                    }
                    ["rx_bytes", "tx_bytes"].map(|key| {
                        read(p.join("statistics").join(key))
                            .parse::<u64>()
                            .unwrap_or(0)
                    })
                } else {
                    if name.starts_with("ram") || name.starts_with("loop") {
                        continue;
                    }
                    let data = read(p.join("stat"));
                    let fields: Vec<_> = data.split_whitespace().collect();
                    if fields.len() < 7 {
                        continue;
                    }
                    [2usize, 6].map(|i| fields[i].parse::<u64>().unwrap_or(0).saturating_mul(512))
                };
                let [a, b] = [0, 1].map(|i| {
                    let n = bytes[i];
                    let (t, old) = self
                        .prev
                        .insert((p.clone(), i), (now, n))
                        .unwrap_or((now, n));
                    n.saturating_sub(old) as f64
                        / now.duration_since(t).as_secs_f64().max(0.001)
                        / 1048576.
                });
                out.push(format!("{name:18} {a:8.2} / {b:8.2} MiB/s"))
            }
            out.push(String::new())
        }
        if let Ok(r) = Command::new("df")
            .args(["-B1", "--output=used,avail", "/"])
            .env("LC_ALL", "C")
            .output()
        {
            let data = String::from_utf8_lossy(&r.stdout);
            let v: Vec<_> = data
                .split_whitespace()
                .filter_map(|s| s.parse::<f64>().ok())
                .collect();
            if let [a, b] = v[..] {
                out.push(format!(
                    "Raiz   {:.1} GiB usados   {:.1} GiB livres",
                    a / 1073741824.,
                    b / 1073741824.
                ))
            }
        }
        out.push("\nGPU".into());
        let n = out.len();
        for p in paths("/sys/class/drm") {
            let v = read(p.join("device/gpu_busy_percent"));
            if !v.is_empty() {
                out.push(format!(
                    "{}   {v}%",
                    p.file_name().unwrap().to_string_lossy()
                ))
            }
        }
        let driver = paths("/sys/bus/pci/drivers/nvidia");
        if !driver.is_empty()
            && !driver
                .iter()
                .any(|p| read(p.join("power/runtime_status")) == "suspended")
        {
            if let Ok(r) = Command::new("timeout")
                .args([
                    "1",
                    "nvidia-smi",
                    "--query-gpu=name,utilization.gpu,memory.used,temperature.gpu",
                    "--format=csv,noheader",
                ])
                .output()
            {
                if r.status.success() {
                    out.push(format!("{} °C", String::from_utf8_lossy(&r.stdout).trim()))
                }
            }
        }
        if n == out.len() {
            out.push("Sem dados do driver".into())
        }
        out.push("\nTEMPERATURAS".into());
        for dir in paths("/sys/class/hwmon") {
            for p in paths(&dir) {
                let key = p.file_name().unwrap().to_string_lossy();
                if !key.starts_with("temp") || !key.ends_with("_input") {
                    continue;
                }
                let mut label = read(dir.join(key.replace("_input", "_label")));
                if label.is_empty() {
                    label = key.into()
                }
                if let Ok(t) = read(p).parse::<f64>() {
                    out.push(format!(
                        "{}   {label}   {:.1} °C",
                        read(dir.join("name")),
                        t / 1000.
                    ))
                }
            }
        }
        out.join("\n")
    }
}
#[link(name = "libgtk-3.so.0", kind = "dylib", modifiers = "+verbatim")]
#[link(name = "libglib-2.0.so.0", kind = "dylib", modifiers = "+verbatim")]
#[link(name = "libgobject-2.0.so.0", kind = "dylib", modifiers = "+verbatim")]
extern "C" {
    fn gtk_init(a: Ptr, b: Ptr);
    fn gtk_window_new(t: i32) -> Ptr;
    fn gtk_window_set_title(w: Ptr, t: *const c_char);
    fn gtk_window_set_default_size(w: Ptr, x: i32, y: i32);
    fn gtk_scrolled_window_new(x: Ptr, y: Ptr) -> Ptr;
    fn gtk_container_add(w: Ptr, c: Ptr);
    fn gtk_widget_show_all(w: Ptr);
    fn gtk_label_new(s: *const c_char) -> Ptr;
    fn gtk_label_set_text(l: Ptr, t: *const c_char);
    fn gtk_label_set_selectable(l: Ptr, b: i32);
    fn gtk_main();
    fn gtk_main_quit();
    fn g_timeout_add_seconds(s: u32, f: unsafe extern "C" fn(Ptr) -> i32, d: Ptr) -> u32;
    fn g_signal_connect_data(
        w: Ptr,
        n: *const c_char,
        f: unsafe extern "C" fn(Ptr, Ptr),
        d: Ptr,
        g: Ptr,
        flags: u32,
    ) -> usize;
}
unsafe extern "C" fn refresh(data: Ptr) -> i32 {
    let panel = &mut *data.cast::<Panel>();
    let text = CString::new(panel.sample()).unwrap_or_default();
    gtk_label_set_text(panel.label, text.as_ptr());
    1
}
unsafe extern "C" fn close(_: Ptr, _: Ptr) {
    gtk_main_quit()
}
fn main() {
    let mut panel = Panel::default();
    if std::env::args().any(|arg| arg == "--once") {
        panel.sample();
        std::thread::sleep(Duration::from_secs(1));
        println!("{}", panel.sample());
        return;
    }
    // GTK dispatches the timer on this thread while panel and the label are alive.
    unsafe {
        let nil = std::ptr::null_mut();
        gtk_init(nil, nil);
        let w = gtk_window_new(0);
        gtk_window_set_title(w, c"NitroTask • Recursos".as_ptr());
        gtk_window_set_default_size(w, 590, 520);
        let scroll = gtk_scrolled_window_new(nil, nil);
        gtk_container_add(w, scroll);
        panel.label = gtk_label_new(c"".as_ptr());
        gtk_label_set_selectable(panel.label, 1);
        gtk_container_add(scroll, panel.label);
        let data = std::ptr::addr_of_mut!(panel).cast();
        refresh(data);
        g_timeout_add_seconds(3, refresh, data);
        g_signal_connect_data(w, c"destroy".as_ptr(), close, nil, nil, 0);
        gtk_widget_show_all(w);
        gtk_main()
    }
}
