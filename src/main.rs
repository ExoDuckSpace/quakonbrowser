use winit::{
    application::ApplicationHandler,
    event::WindowEvent,
    event_loop::{ActiveEventLoop, EventLoop},
    window::{Window, WindowId},
};
use wry::{WebView, WebViewBuilder};

const HTML: &str = r##"<!doctype html>
<html>
<head>
<meta charset="utf-8">
<style>
* { box-sizing: border-box; }
body { margin: 0; font: 14px system-ui, sans-serif; background: #f3f4f6; }
#bar { height: 42px; display: flex; align-items: center; gap: 6px; padding: 5px 8px; }
button { height: 30px; min-width: 32px; border: 0; border-radius: 5px; background: white; cursor: pointer; }
button:hover { background: #e5e7eb; }
#url { flex: 1; height: 30px; border: 1px solid #d1d5db; border-radius: 6px; padding: 0 10px; }
#tabs { height: 36px; display: flex; gap: 4px; padding: 3px 8px; overflow-x: auto; }
.tab { max-width: 180px; min-width: 90px; padding: 0 10px; overflow: hidden; white-space: nowrap; text-overflow: ellipsis; }
.tab.active { background: #dbeafe; }
#pages { position: absolute; top: 78px; bottom: 0; width: 100%; background: white; }
iframe { width: 100%; height: 100%; border: 0; display: none; }
iframe.active { display: block; }
</style>
</head>
<body>
<div id="bar">
  <button onclick="go(-1)" title="Back">←</button>
  <button onclick="go(1)" title="Forward">→</button>
  <button onclick="reload()" title="Reload">⟳</button>
  <button onclick="home()" title="Home">⌂</button>
  <input id="url" value="https://duckduckgo.com" spellcheck="false">
  <button onclick="newTab()" title="New tab">＋</button>
</div>
<div id="tabs"></div>
<div id="pages"></div>
<script>
const tabs = [];
let current = -1;

function normalize(s) {
  s = s.trim();
  if (!s) return "https://duckduckgo.com";
  if (/^[a-zA-Z][a-zA-Z0-9+.-]*:/.test(s)) return s;
  if (s.includes(".") && !s.includes(" ")) return "https://" + s;
  return "https://duckduckgo.com/?q=" + encodeURIComponent(s);
}
function addTab(url) {
  const frame = document.createElement("iframe");
  frame.src = url;
  document.getElementById("pages").appendChild(frame);
  tabs.push({ frame, url });
  select(tabs.length - 1);
}
function select(i) {
  current = i;
  tabs.forEach((t, n) => {
    t.frame.classList.toggle("active", n === i);
  });
  drawTabs();
  document.getElementById("url").value = tabs[i].url;
}
function drawTabs() {
  const box = document.getElementById("tabs");
  box.replaceChildren();
  tabs.forEach((t, i) => {
    const b = document.createElement("button");
    b.className = "tab" + (i === current ? " active" : "");
    b.textContent = "Tab " + (i + 1) + "  ×";
    b.title = t.url;
    b.onclick = (e) => {
      if (e.offsetX > b.clientWidth - 25 && tabs.length > 1) closeTab(i);
      else select(i);
    };
    box.appendChild(b);
  });
}
function closeTab(i) {
  tabs[i].frame.remove();
  tabs.splice(i, 1);
  select(Math.max(0, i - 1));
}
function navigate(value) {
  const url = normalize(value);
  tabs[current].url = url;
  tabs[current].frame.src = url;
  document.getElementById("url").value = url;
  drawTabs();
}
function go(delta) {
  try { tabs[current].frame.contentWindow.history.go(delta); }
  catch (_) {}
}
function reload() {
  try { tabs[current].frame.contentWindow.location.reload(); }
  catch (_) { tabs[current].frame.src = tabs[current].url; }
}
function home() { navigate("https://duckduckgo.com"); }
function newTab() { addTab("https://duckduckgo.com"); }
document.getElementById("url").addEventListener("keydown", e => {
  if (e.key === "Enter") navigate(e.target.value);
});
addTab("https://duckduckgo.com");
</script>
</body>
</html>"##;

#[derive(Default)]
struct App {
    window: Option<Window>,
    _webview: Option<WebView>,
}

impl ApplicationHandler for App {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.window.is_some() {
            return;
        }

        let window = event_loop
            .create_window(
                Window::default_attributes()
                    .with_title("Rust Browser")
                    .with_inner_size(winit::dpi::LogicalSize::new(1200.0, 800.0)),
            )
            .expect("failed to create window");

        let webview = WebViewBuilder::new()
            .with_html(HTML)
            .expect("failed to load browser UI")
            .build(&window)
            .expect("failed to create webview");

        self.window = Some(window);
        self._webview = Some(webview);
    }

    fn window_event(
        &mut self,
        event_loop: &ActiveEventLoop,
        _window_id: WindowId,
        event: WindowEvent,
    ) {
        if let WindowEvent::CloseRequested = event {
            event_loop.exit();
        }
    }
}

fn main() {
    let event_loop = EventLoop::new().expect("failed to create event loop");
    event_loop.run_app(&mut App::default()).expect("event loop failed");
}
