mod core;
mod voice;

use core::{fetch_models, stream_chat, ChatError, Message, Store, FREE_LIMIT, RELAY_MODEL};
use dioxus::prelude::*;

// 照搬 ChatGPT 手机 App 布局：纯黑底、白字、灰色胶囊；左上汉堡 + Fingo 胶囊，
// 底部大圆角胶囊输入框（+ / 问问 Fingo / 麦克风 / 白色圆形发送），
// 左侧抽屉（大字 Fingo + 菜单 + 历史 + 底部聊天胶囊与设置齿轮）。
const CSS: &str = r#"
* { box-sizing: border-box; margin: 0; padding: 0; -webkit-tap-highlight-color: transparent; }
body { background: var(--bg); color: var(--fg); font-family: sans-serif; }
.app { position: relative; display: flex; flex-direction: column; height: 100vh;
  max-width: 720px; margin: 0 auto; overflow: hidden;
  --bg: #000; --fg: #fff; --muted: #8e8e8e; --faint: #666;
  --panel: #1f1f1f; --panel2: #262626; --bubble: #2f2f2f; --border: #1a1a1a;
  --on-accent: #000; background: var(--bg); color: var(--fg);
  transition: background .3s ease, color .3s ease; }
.app.theme-light { --bg: #fff; --fg: #0d0d0d; --muted: #6b6b6b; --faint: #9a9a9a;
  --panel: #f0f0f0; --panel2: #e9e9e9; --bubble: #f0f0f0; --border: #e6e6e6; }
@media (prefers-color-scheme: light) {
  .app.theme-system { --bg: #fff; --fg: #0d0d0d; --muted: #6b6b6b; --faint: #9a9a9a;
    --panel: #f0f0f0; --panel2: #e9e9e9; --bubble: #f0f0f0; --border: #e6e6e6; }
}
button { font-family: inherit; cursor: pointer; }

/* 顶栏 */
.topbar { display: flex; align-items: center; gap: 10px; padding: 14px 16px 8px; }
.iconbtn { background: none; border: none; color: var(--fg); width: 40px; height: 40px;
  display: flex; align-items: center; justify-content: center; font-size: 20px;
  border-radius: 50%; transition: background .2s, transform .15s; position: relative; }
.iconbtn:active { background: var(--panel2); transform: scale(.94); }
.burger { flex-direction: column; gap: 6px; }
.burger i { display: block; width: 20px; height: 2px; background: var(--fg); border-radius: 2px; }
.burger .dot { position: absolute; top: 7px; right: 5px; width: 8px; height: 8px;
  border-radius: 50%; background: var(--accent); }
.pill { background: var(--panel); color: var(--fg); border: none; border-radius: 999px;
  padding: 9px 18px; font-size: 16px; font-weight: 600; transition: transform .15s; }
.pill:active { transform: scale(.96); }
.spacer { flex: 1; }
/* 顶部模型选择器 */
.modelpill { background: none; color: var(--muted); border: none; border-radius: 999px;
  padding: 8px 10px; font-size: 14px; display: flex; align-items: center; gap: 5px;
  max-width: 46vw; transition: background .2s, transform .15s; }
.modelpill:active { background: var(--panel); transform: scale(.96); }
.modelpill .mname { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
.modelpill .chev { font-size: 11px; transition: transform .28s cubic-bezier(.32,.72,.24,1); }
.modelpill.open .chev { transform: rotate(180deg); }
.modelmenu-scrim { position: absolute; inset: 0; z-index: 8; }
.modelmenu { position: absolute; top: 62px; left: 62px; z-index: 9; min-width: 220px;
  max-width: 78vw; max-height: 46vh; overflow-y: auto; background: var(--panel);
  border: 1px solid var(--border); border-radius: 18px; padding: 6px;
  box-shadow: 0 18px 50px rgba(0,0,0,.55); transform-origin: top left;
  animation: menupop .26s cubic-bezier(.32,.72,.24,1) both; }
@keyframes menupop { from { opacity: 0; transform: translateY(-8px) scale(.96); }
  to { opacity: 1; transform: none; } }
.modelmenu .mitem { width: 100%; background: none; border: none; color: var(--fg);
  font-size: 15px; text-align: left; padding: 12px 12px; border-radius: 12px;
  display: flex; align-items: center; gap: 10px; word-break: break-all;
  transition: background .18s; }
.modelmenu .mitem:active { background: var(--panel2); }
.modelmenu .mitem .dot { width: 8px; height: 8px; border-radius: 50%; flex-shrink: 0;
  background: transparent; }
.modelmenu .mitem.on { background: var(--panel2); font-weight: 600; }
.modelmenu .mitem.on .dot { background: var(--accent); }
.modelmenu .mnote { color: var(--muted); font-size: 13px; line-height: 1.6; padding: 10px 12px; }

/* 消息区 */
.msgs { flex: 1; overflow-y: auto; padding: 16px; display: flex;
  flex-direction: column; gap: 20px; scroll-behavior: smooth; }
.empty { flex: 1; }
@keyframes rise { from { opacity: 0; transform: translateY(8px); } to { opacity: 1; transform: none; } }
.msg { max-width: 85%; line-height: 1.65; white-space: pre-wrap; word-break: break-word;
  font-size: 16px; animation: rise .28s ease both; }
.msg.user { align-self: flex-end; background: var(--bubble); padding: 10px 16px; border-radius: 22px; }
.msg.assistant { align-self: flex-start; padding: 2px 2px; }
.msg.assistant.streaming::after { content: "▍"; color: var(--accent); animation: blink 1s steps(1) infinite; }
@keyframes blink { 50% { opacity: 0; } }
.dots span { display: inline-block; width: 7px; height: 7px; margin-right: 5px;
  border-radius: 50%; background: var(--accent); animation: bounce 1.2s infinite; }
.dots span:nth-child(2) { animation-delay: .15s; } .dots span:nth-child(3) { animation-delay: .3s; }
@keyframes bounce { 0%,60%,100% { transform: none; opacity: .4; } 30% { transform: translateY(-5px); opacity: 1; } }
.err { color: #ff8a7a; padding: 6px 20px; font-size: 13px; white-space: pre-wrap; }
.hint { color: var(--muted); padding: 6px 20px; font-size: 13px; }
.trialbar { margin: 0 16px 10px; background: var(--panel); border-radius: 18px;
  padding: 14px 16px; display: flex; align-items: center; gap: 12px;
  font-size: 14px; line-height: 1.55; animation: rise .3s ease both; }
.trialbar span { flex: 1; }
.trialbar button { background: var(--accent); color: var(--on-accent); border: none;
  border-radius: 999px; padding: 9px 16px; font-size: 14px; font-weight: 600;
  flex-shrink: 0; transition: transform .15s; }
.trialbar button:active { transform: scale(.95); }

/* 快捷入口（空状态，输入框上方） */
.quick { padding: 0 24px 14px; display: flex; flex-direction: column; gap: 18px; }
.quick button { background: none; border: none; color: var(--fg); font-size: 16px;
  text-align: left; display: flex; gap: 14px; align-items: center; padding: 2px 0;
  animation: rise .35s ease both; transition: color .2s, transform .15s; }
.quick button:active { color: var(--fg); transform: translateX(3px); }
.quick .qicon { color: var(--muted); font-size: 18px; width: 22px; text-align: center; }

/* 底部胶囊输入框 */
.composer-wrap { padding: 4px 12px 20px; }
.composer { display: flex; align-items: flex-end; gap: 4px; background: var(--panel);
  border-radius: 28px; padding: 6px 6px 6px 8px; transition: background .2s; }
.composer:focus-within { background: var(--panel2); }
.composer textarea { flex: 1; background: transparent; color: var(--fg); border: none;
  padding: 10px 4px; font-size: 16px; line-height: 1.45; resize: none;
  outline: none; font-family: inherit; max-height: 130px; }
.composer textarea::placeholder { color: var(--muted); }
.round { background: none; border: none; color: var(--fg); width: 40px; height: 40px;
  border-radius: 50%; font-size: 22px; flex-shrink: 0; display: flex;
  align-items: center; justify-content: center; transition: background .2s, transform .15s; }
.round:active { background: var(--panel2); transform: scale(.92); }
.round.mic.listening { background: var(--accent); color: var(--on-accent); animation: pulse 1.2s ease-in-out infinite; }
@keyframes pulse { 50% { transform: scale(1.08); } }
.send { background: var(--accent); color: var(--on-accent); border: none; border-radius: 50%;
  width: 40px; height: 40px; font-size: 18px; font-weight: 700; flex-shrink: 0;
  display: flex; align-items: center; justify-content: center;
  transition: transform .15s, opacity .2s; }
.send:active { transform: scale(.9); }
.send:disabled { opacity: .35; }
.wave { display: flex; align-items: center; gap: 2.5px; height: 16px; }
.wave i { display: block; width: 2.5px; background: var(--on-accent); border-radius: 2px; }
.wave i:nth-child(1) { height: 7px; } .wave i:nth-child(2) { height: 14px; }
.wave i:nth-child(3) { height: 10px; } .wave i:nth-child(4) { height: 15px; }
.wave i:nth-child(5) { height: 7px; }

/* 抽屉 */
.scrim { position: absolute; inset: 0; background: rgba(0,0,0,.55); z-index: 10;
  opacity: 0; pointer-events: none; transition: opacity .32s ease; }
.scrim.open { opacity: 1; pointer-events: auto; }
.drawer { position: absolute; top: 0; left: 0; bottom: 0; width: 82%; max-width: 340px;
  background: var(--bg); z-index: 11; display: flex; flex-direction: column;
  padding: 22px 20px 26px; transform: translateX(-105%);
  transition: transform .34s cubic-bezier(.32,.72,.24,1);
  border-right: 1px solid var(--border); border-radius: 0 24px 24px 0; }
.drawer.open { transform: none; box-shadow: 24px 0 60px rgba(0,0,0,.6); }
.drawer-head { display: flex; align-items: center; justify-content: space-between; }
.drawer-head .brand { font-size: 30px; font-weight: 700; letter-spacing: .3px; }
.menu { margin-top: 30px; display: flex; flex-direction: column; gap: 4px; }
.menu button { background: none; border: none; color: var(--fg); font-size: 17px;
  text-align: left; padding: 12px 6px; border-radius: 12px; display: flex;
  gap: 16px; align-items: center; transition: background .2s; }
.menu button:active { background: var(--panel); }
.menu .micon { width: 24px; text-align: center; color: var(--fg); }
.section { color: var(--muted); font-size: 14px; margin: 26px 6px 8px; }
.history { flex: 1; overflow-y: auto; display: flex; flex-direction: column; gap: 2px; }
.history .item { color: var(--fg); font-size: 16px; padding: 4px 2px 4px 6px; border-radius: 12px;
  display: flex; align-items: center; gap: 4px; animation: rise .28s ease both;
  transition: background .2s, opacity .2s; }
.history .item.on { background: var(--panel); }
.history .item-main { flex: 1; min-width: 0; background: none; border: none; color: var(--fg);
  font-size: 16px; text-align: left; padding: 8px 2px; display: flex; align-items: center; gap: 10px; }
.history .item-title { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
.history .item .dot { width: 8px; height: 8px; border-radius: 50%; background: var(--accent); flex-shrink: 0; }
.history .item-del { background: none; border: none; color: var(--muted); width: 36px; height: 36px;
  border-radius: 50%; font-size: 15px; flex-shrink: 0; display: flex; align-items: center;
  justify-content: center; transition: background .2s, color .2s, transform .15s; }
.history .item-del:active { background: var(--panel2); color: #ff8a7a; transform: scale(.9); }
.history .none { color: var(--faint); font-size: 15px; padding: 11px 6px; }
.drawer-foot { display: flex; align-items: center; justify-content: space-between; margin-top: 16px; }
.chatpill { background: var(--accent); color: var(--on-accent); border: none; border-radius: 999px;
  padding: 14px 30px; font-size: 17px; font-weight: 600; display: flex; gap: 10px;
  align-items: center; transition: transform .15s; }
.chatpill:active { transform: scale(.95); }
.gear { background: var(--panel2); color: var(--fg); border: none; border-radius: 50%;
  width: 52px; height: 52px; font-size: 22px; display: flex; align-items: center;
  justify-content: center; transition: transform .3s; }
.gear:active { transform: rotate(40deg) scale(.94); }

/* 设置页 */
.settings { flex: 1; padding: 10px 20px 24px; display: flex; flex-direction: column;
  gap: 18px; overflow-y: auto; animation: rise .3s ease both; }
.settings h2 { font-size: 26px; font-weight: 700; }
label { font-size: 13px; color: var(--muted); display: block; }
input.f { width: 100%; background: var(--panel); color: var(--fg); border: 1px solid var(--border);
  border-radius: 14px; padding: 13px 15px; font-size: 15px; margin-top: 7px; outline: none;
  transition: border-color .2s; }
input.f:focus { border-color: var(--muted); }
.modelrow { display: flex; gap: 10px; align-items: stretch; margin-top: 7px; }
.modelrow input.f { margin-top: 0; flex: 1; min-width: 0; }
.fetchbtn { background: var(--panel2); color: var(--fg); border: 1px solid var(--border);
  border-radius: 14px; padding: 0 18px; font-size: 14px; font-weight: 600; flex-shrink: 0;
  transition: transform .15s, opacity .2s; }
.fetchbtn:active { transform: scale(.96); }
.fetchbtn:disabled { opacity: .45; }
.models { background: var(--panel); border: 1px solid var(--border); border-radius: 14px;
  max-height: 216px; overflow-y: auto; padding: 6px; display: flex; flex-direction: column;
  animation: rise .28s ease both; }
.modelitem { background: none; border: none; color: var(--fg); font-size: 14px; text-align: left;
  padding: 11px 12px; border-radius: 10px; display: flex; align-items: center; gap: 10px;
  word-break: break-all; transition: background .2s; }
.modelitem:active { background: var(--panel2); }
.modelitem .dot { width: 8px; height: 8px; border-radius: 50%; flex-shrink: 0;
  background: transparent; }
.modelitem.on { background: var(--panel2); font-weight: 600; }
.modelitem.on .dot { background: var(--accent); }
.fetcherr { color: #ff8a7a; font-size: 13px; line-height: 1.6; white-space: pre-wrap; }
.save { background: var(--accent); color: var(--on-accent); border: none; border-radius: 999px;
  padding: 14px; font-size: 16px; font-weight: 600; transition: transform .15s; }
.save:active { transform: scale(.97); }
.note { color: var(--muted); font-size: 12px; line-height: 1.7; }
.seg { display: flex; background: var(--panel); border-radius: 999px; padding: 4px; gap: 4px; }
.seg button { flex: 1; background: none; border: none; color: var(--muted);
  border-radius: 999px; padding: 9px 0; font-size: 14px; transition: all .2s; }
.seg button.on { background: var(--panel2); color: var(--fg); font-weight: 600; }
.swatches { display: flex; gap: 14px; padding: 4px 2px; }
.swatch { width: 34px; height: 34px; border-radius: 50%; border: 2px solid transparent;
  transition: transform .15s; padding: 0; }
.swatch:active { transform: scale(.9); }
.swatch.on { border-color: var(--fg); box-shadow: 0 0 0 2px var(--bg), 0 0 0 4px var(--fg); }
"#;

fn main() {
    dioxus::launch(App);
}

#[component]
fn App() -> Element {
    let mut store = use_signal(Store::load);
    let mut input = use_signal(String::new);
    let mut busy = use_signal(|| false);
    let mut error = use_signal(String::new);
    let mut hint = use_signal(String::new);
    let mut listening = use_signal(|| false);
    let mut drawer_open = use_signal(|| false);
    let mut show_settings = use_signal(|| false);
    let mut f_url = use_signal(String::new);
    let mut f_key = use_signal(String::new);
    let mut f_model = use_signal(String::new);
    let mut models = use_signal(Vec::<String>::new);
    let mut fetching = use_signal(|| false);
    let mut fetch_err = use_signal(String::new);
    let mut trial_end = use_signal(|| false);
    let mut model_menu_open = use_signal(|| false);

    let rows = (input.read().matches('\n').count() + 1).clamp(1, 5);
    let messages = store.read().active().messages.clone();
    let sessions = store.read().sessions.clone();
    let active_id = store.read().active_id.clone();
    let last_idx = messages.len().saturating_sub(1);
    let has_text = !input.read().trim().is_empty();

    // 用设置页当前填的地址和 Key 拉模型列表，点选即可，不用手填。
    let mut fetch_model_list = move || {
        if fetching() {
            return;
        }
        let url = f_url.read().clone();
        let key = f_key.read().clone();
        fetching.set(true);
        fetch_err.set(String::new());
        spawn(async move {
            match fetch_models(&url, &key).await {
                Ok(list) => {
                    // 当前模型不在列表里时，默认选中第一个
                    if !list.iter().any(|m| m == &*f_model.read()) {
                        if let Some(first) = list.first() {
                            f_model.set(first.clone());
                        }
                    }
                    {
                        let mut st = store.write();
                        st.available_models = list.clone();
                        st.save();
                    }
                    models.set(list);
                }
                Err(e) => {
                    models.set(Vec::new());
                    fetch_err.set(format!("{e}（也可以在上面手填模型名）"));
                }
            }
            fetching.set(false);
        });
    };

    let mut open_settings = move || {
        let p = store.read().profile.clone();
        let has_key = !p.api_key.trim().is_empty();
        f_url.set(p.base_url);
        f_key.set(p.api_key);
        f_model.set(p.model);
        fetch_err.set(String::new());
        drawer_open.set(false);
        show_settings.set(true);
        // 已存过 Key 就自动识别一次模型，省得点按钮
        if has_key {
            fetch_model_list();
        }
    };

    let mut new_chat = move || {
        let mut s = store.write();
        s.new_session();
        s.save();
        error.set(String::new());
        drawer_open.set(false);
        show_settings.set(false);
    };

    let mut clear_current = move || {
        let mut s = store.write();
        s.active_mut().messages.clear();
        s.active_mut().title = "新对话".to_string();
        s.save();
        error.set(String::new());
        drawer_open.set(false);
        show_settings.set(false);
    };

    let send = move |_| {
        let text = input.read().trim().to_string();
        if text.is_empty() || busy() {
            return;
        }
        input.set(String::new());
        error.set(String::new());
        hint.set(String::new());
        trial_end.set(false);
        let (profile, history, device_id) = {
            let mut s = store.write();
            s.active_mut().messages.push(Message { role: "user".into(), content: text });
            s.active_mut().refresh_title();
            s.active_mut().messages.push(Message { role: "assistant".into(), content: String::new() });
            s.save();
            let device_id = if s.use_relay { Some(s.device_id.clone()) } else { None };
            (s.effective_profile(), { let m = &s.active().messages; m[..m.len() - 1].to_vec() }, device_id)
        };
        busy.set(true);
        spawn(async move {
            let result = stream_chat(&profile, &history, device_id.as_deref(), |chunk| {
                if let Some(last) = store.write().active_mut().messages.last_mut() {
                    last.content.push_str(chunk);
                }
            })
            .await;
            match result {
                Ok(remaining) => {
                    if let Some(n) = remaining {
                        let mut s = store.write();
                        s.free_remaining = Some(n);
                        s.save();
                        if n > 0 {
                            hint.set(format!("体验模式：免费还剩 {n} 条"));
                        }
                    }
                }
                Err(ChatError::FreeExhausted(msg)) => {
                    // 免费次数用完：去掉空的助手消息，弹提示引导填自己的 API
                    let mut s = store.write();
                    if s.active().messages.last().map(|m| m.content.is_empty()).unwrap_or(false) {
                        s.active_mut().messages.pop();
                    }
                    s.free_remaining = Some(0);
                    s.save();
                    error.set(msg);
                    trial_end.set(true);
                }
                Err(ChatError::Other(e)) => error.set(e),
            }
            store.read().save();
            busy.set(false);
        });
    };

    let mic = move |_| {
        if listening() {
            voice::stop_recognition();
            listening.set(false);
            hint.set(String::new());
            return;
        }
        error.set(String::new());
        match voice::start_recognition(move |text| {
            let cur = input.read().clone();
            input.set(if cur.is_empty() { text } else { format!("{cur}{text}") });
            listening.set(false);
            hint.set(String::new());
        }) {
            Ok(()) => {
                listening.set(true);
                hint.set("正在聆听…再点一次麦克风停止".to_string());
            }
            Err(e) => error.set(e),
        }
    };

    let accent = store.read().accent.clone();
    let theme = store.read().theme.clone();
    let use_relay = store.read().use_relay;
    let free_remaining = store.read().free_remaining;
    let current_model = if use_relay {
        RELAY_MODEL.to_string()
    } else if store.read().profile.model.trim().is_empty() {
        "未选模型".to_string()
    } else {
        store.read().profile.model.clone()
    };
    let selectable_models: Vec<String> = if use_relay {
        vec![RELAY_MODEL.to_string()]
    } else {
        let mut list = store.read().available_models.clone();
        let cur = store.read().profile.model.clone();
        if !cur.trim().is_empty() && !list.contains(&cur) {
            list.insert(0, cur);
        }
        list
    };

    rsx! {
        style { {CSS} }
        div {
            class: "app theme-{theme}",
            style: "--accent: {accent};",
            // 顶栏：汉堡 + Fingo 胶囊 / 右上新对话
            div { class: "topbar",
                button { class: "iconbtn burger", onclick: move |_| drawer_open.set(true),
                    i {} i {}
                    span { class: "dot" }
                }
                button { class: "pill", onclick: move |_| drawer_open.set(true), "Fingo" }
                button {
                    class: if model_menu_open() { "modelpill open" } else { "modelpill" },
                    title: "选择模型",
                    onclick: move |_| {
                        let open = model_menu_open();
                        model_menu_open.set(!open);
                    },
                    span { class: "mname", "{current_model}" }
                    span { class: "chev", "▾" }
                }
                div { class: "spacer" }
                // 右上角新会话（ChatGPT 同款 compose：圆角方框 + 实心斜笔）
                button { class: "iconbtn", title: "新会话", onclick: move |_| new_chat(),
                    svg {
                        width: "26", height: "26", view_box: "0 0 24 24",
                        // 方框：右上角开口让笔穿出，圆角 3.2，线宽与顶栏图标一致
                        path {
                            d: "M12.8 5.2H8a3.2 3.2 0 0 0-3.2 3.2v7.6A3.2 3.2 0 0 0 8 19.2h7.6a3.2 3.2 0 0 0 3.2-3.2v-4.8",
                            fill: "none", stroke: "currentColor", stroke_width: "1.9",
                            stroke_linecap: "round", stroke_linejoin: "round",
                        }
                        // 实心斜笔：笔尖指向框内，尾端圆头
                        path {
                            d: "M10.4 13.6 13.06 13.14 19.7 6.5a1.55 1.55 0 0 0-2.2-2.2l-6.64 6.64Z",
                            fill: "currentColor", stroke: "currentColor", stroke_width: "0.6",
                            stroke_linejoin: "round",
                        }
                    }
                }
            }

            if model_menu_open() {
                div { class: "modelmenu-scrim", onclick: move |_| model_menu_open.set(false) }
                div { class: "modelmenu",
                    if selectable_models.is_empty() {
                        p { class: "mnote", "还没拉到模型列表，去设置里填好 API 点「获取模型」。" }
                        button { class: "mitem", onclick: move |_| {
                            model_menu_open.set(false);
                            open_settings();
                        },
                            span { class: "dot" }
                            "去设置获取模型"
                        }
                    } else {
                        for name in selectable_models.iter() {
                            button {
                                key: "{name}",
                                class: if *name == current_model { "mitem on" } else { "mitem" },
                                onclick: {
                                    let name = name.clone();
                                    move |_| {
                                        if !use_relay {
                                            let mut st = store.write();
                                            st.profile.model = name.clone();
                                            st.save();
                                        }
                                        model_menu_open.set(false);
                                    }
                                },
                                span { class: "dot" }
                                "{name}"
                            }
                        }
                        if use_relay {
                            p { class: "mnote", "体验模式只有默认模型，填自己的 API 后可选更多。" }
                        }
                    }
                }
            }

            if show_settings() {
                div { class: "settings",
                    h2 { "设置" }
                    label { "聊天方式" }
                    div { class: "seg",
                        button {
                            class: if use_relay { "on" } else { "" },
                            onclick: move |_| {
                                let mut s = store.write();
                                s.use_relay = true;
                                s.save();
                                trial_end.set(false);
                            },
                            "体验模式"
                        }
                        button {
                            class: if use_relay { "" } else { "on" },
                            onclick: move |_| {
                                let mut s = store.write();
                                s.use_relay = false;
                                s.save();
                            },
                            "自己的 API"
                        }
                    }
                    if use_relay {
                        p { class: "note",
                            match free_remaining {
                                Some(n) => format!("打开就能聊，每台设备免费 {FREE_LIMIT} 条，还剩 {n} 条。用完后切到「自己的 API」填你的 Key 继续。"),
                                None => format!("打开就能聊，每台设备免费 {FREE_LIMIT} 条。用完后切到「自己的 API」填你的 Key 继续。"),
                            }
                        }
                    }
                    if !use_relay {
                    label { "Base URL（OpenAI 兼容）"
                        input { class: "f", value: "{f_url}", placeholder: "https://api.openai.com/v1",
                            oninput: move |e| f_url.set(e.value()) } }
                    label { "API Key"
                        input { class: "f", r#type: "password", value: "{f_key}",
                            oninput: move |e| f_key.set(e.value()) } }
                    div {
                        label { "模型" }
                        div { class: "modelrow",
                            input { class: "f", value: "{f_model}", placeholder: "点获取模型自动识别",
                                oninput: move |e| f_model.set(e.value()) }
                            button { class: "fetchbtn", disabled: fetching(),
                                onclick: move |_| fetch_model_list(),
                                if fetching() { "获取中…" } else { "获取模型" } }
                        }
                    }
                    if !fetch_err.read().is_empty() {
                        p { class: "fetcherr", "{fetch_err}" }
                    }
                    if !models.read().is_empty() {
                        div { class: "models",
                            for name in models.read().iter() {
                                button {
                                    key: "{name}",
                                    class: if *name == *f_model.read() { "modelitem on" } else { "modelitem" },
                                    onclick: {
                                        let name = name.clone();
                                        move |_| f_model.set(name.clone())
                                    },
                                    span { class: "dot" }
                                    "{name}"
                                }
                            }
                        }
                        p { class: "note", "点选即可，不用手填。换了地址或 Key，重新点获取模型。" }
                    }
                    button { class: "save", onclick: move |_| {
                        let mut s = store.write();
                        s.profile.base_url = f_url.read().trim().to_string();
                        s.profile.api_key = f_key.read().trim().to_string();
                        s.profile.model = f_model.read().trim().to_string();
                        s.save();
                        show_settings.set(false);
                    }, "保存" }
                    p { class: "note", "只存在本机，只发给你填的接口地址。" }
                    }
                    label { "外观模式" }
                    div { class: "seg",
                        for (value, name) in [("dark", "深色"), ("light", "浅色"), ("system", "跟随系统")] {
                            button {
                                class: if theme == value { "on" } else { "" },
                                onclick: move |_| {
                                    let mut s = store.write();
                                    s.theme = value.to_string();
                                    s.save();
                                },
                                "{name}"
                            }
                        }
                    }
                    label { "强调色" }
                    div { class: "swatches",
                        for color in ["#ffffff", "#a3e635", "#facc15", "#fb923c", "#f472b6", "#a78bfa", "#38bdf8"] {
                            button {
                                class: if accent == color { "swatch on" } else { "swatch" },
                                style: "background: {color};",
                                onclick: move |_| {
                                    let mut s = store.write();
                                    s.accent = color.to_string();
                                    s.save();
                                },
                            }
                        }
                    }
                    p { class: "note", "外观选择存在本机，重启后保持。" }
                }
            } else {
                if messages.is_empty() {
                    div { class: "empty" }
                    div { class: "quick",
                        button { onclick: move |_| input.set("帮我写一段文字：".to_string()),
                            span { class: "qicon", "✎" } "帮我写点东西" }
                        button { onclick: move |_| input.set("解释一下：".to_string()),
                            span { class: "qicon", "◎" } "解释一个概念" }
                        button { onclick: move |_| input.set("陪我聊聊天".to_string()),
                            span { class: "qicon", "◯" } "聊聊天" }
                    }
                } else {
                    div { class: "msgs",
                        for (i, m) in messages.iter().enumerate() {
                            div { key: "{i}",
                                class: if m.role == "assistant" && busy() && i == last_idx {
                                    "msg assistant streaming"
                                } else { "msg {m.role}" },
                                if m.content.is_empty() && busy() {
                                    span { class: "dots", span {} span {} span {} }
                                } else {
                                    "{m.content}"
                                }
                            }
                        }
                    }
                }
                if use_relay && !trial_end() {
                    div { class: "hint",
                        match free_remaining {
                            Some(n) => format!("体验模式 · 免费还剩 {n} 条"),
                            None => format!("体验模式 · 免费 {FREE_LIMIT} 条"),
                        }
                    }
                }
                if trial_end() {
                    div { class: "trialbar",
                        span { "免费体验已用完，填你自己的 API 就能继续聊。" }
                        button { onclick: move |_| open_settings(), "去设置" }
                    }
                }
                if !hint.read().is_empty() {
                    div { class: "hint", "{hint}" }
                }
                if !error.read().is_empty() {
                    div { class: "err", "{error}" }
                }
                // 底部胶囊输入框
                div { class: "composer-wrap",
                    div { class: "composer",
                        button { class: "round", onclick: move |_| open_settings(), "+" }
                        textarea {
                            value: "{input}",
                            rows: "{rows}",
                            placeholder: "问问 Fingo",
                            oninput: move |e| input.set(e.value()),
                        }
                        button {
                            class: if listening() { "round mic listening" } else { "round mic" },
                            onclick: mic,
                            "🎙"
                        }
                        if has_text {
                            button { class: "send", disabled: busy(), onclick: send, "↑" }
                        } else {
                            button { class: "send", onclick: mic,
                                span { class: "wave", i {} i {} i {} i {} i {} }
                            }
                        }
                    }
                }
            }

            // 抽屉
            div {
                class: if drawer_open() { "scrim open" } else { "scrim" },
                onclick: move |_| drawer_open.set(false),
            }
            div { class: if drawer_open() { "drawer open" } else { "drawer" },
                div { class: "drawer-head",
                    span { class: "brand", "Fingo" }
                    button { class: "iconbtn", onclick: move |_| drawer_open.set(false), "⌕" }
                }
                div { class: "menu",
                    button { onclick: move |_| new_chat(),
                        span { class: "micon", "✎" } "新聊天" }
                    button { onclick: move |_| open_settings(),
                        span { class: "micon", "⚿" } "API 设置" }
                    button { onclick: move |_| clear_current(),
                        span { class: "micon", "🗑" } "清空当前对话" }
                }
                div { class: "section", "最近的对话" }
                div { class: "history",
                    for session in sessions.iter() {
                        div {
                            key: "{session.id}",
                            class: if session.id == active_id { "item on" } else { "item" },
                            button { class: "item-main",
                                onclick: {
                                    let id = session.id.clone();
                                    move |_| {
                                        let mut s = store.write();
                                        s.switch_session(&id);
                                        s.save();
                                        drawer_open.set(false);
                                        show_settings.set(false);
                                    }
                                },
                                if session.id == active_id {
                                    span { class: "dot" }
                                }
                                span { class: "item-title", "{session.title}" }
                            }
                            button { class: "item-del", title: "删除会话",
                                onclick: {
                                    let id = session.id.clone();
                                    move |_| {
                                        let mut s = store.write();
                                        s.delete_session(&id);
                                        s.save();
                                    }
                                },
                                "🗑"
                            }
                        }
                    }
                }
                div { class: "drawer-foot",
                    button { class: "chatpill", onclick: move |_| {
                        drawer_open.set(false);
                        show_settings.set(false);
                    }, "✎ 聊天" }
                    button { class: "gear", onclick: move |_| open_settings(), "⚙" }
                }
            }
        }
    }
}
