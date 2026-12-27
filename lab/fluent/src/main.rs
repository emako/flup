//! Capture real xdialog frames and AccessKit snapshots for the offline handbook.
//! This fixture is a developer tool. _test-hooks is not an application ABI.
use base64::{engine::general_purpose::STANDARD, Engine};
use image::{codecs::png::PngEncoder, ExtendedColorType, ImageEncoder};
use serde_json::json;
use std::{fs, path::Path};
use xdialog::{__test::*, XDialogBackend, XDialogIcon, XDialogOptions, XDialogResult};

fn key(key: Key, pressed: bool) -> Event {
    Event::Key {
        key,
        pressed,
        repeat: false,
        shift: false,
    }
}

fn main() {
    assert_eq!(RENDERER, "d2d", "Use Windows to regenerate this fixture");
    let mut frames = Vec::new();
    for (lang, labels) in [
        (
            "zh-CN",
            [
                "安装更新？",
                "保存工作后，flup 将关闭应用并安装版本 1.0.1。",
                "稍后",
                "立即更新",
                "正在安装更新",
                "正在校验应用文件…",
                "取消",
            ],
        ),
        (
            "zh-TW",
            [
                "要安裝更新嗎？",
                "儲存工作後，flup 將關閉應用程式並安裝 1.0.1 版。",
                "稍後",
                "立即更新",
                "正在安裝更新",
                "正在驗證應用程式檔案…",
                "取消",
            ],
        ),
        (
            "ja",
            [
                "更新しますか？",
                "作業を保存すると、flup はアプリを閉じてバージョン 1.0.1 をインストールします。",
                "後で",
                "今すぐ更新",
                "更新をインストール中",
                "アプリのファイルを検証しています…",
                "キャンセル",
            ],
        ),
        (
            "en",
            [
                "Install the update?",
                "After you save your work, flup will close the app and install version 1.0.1.",
                "Later",
                "Update now",
                "Installing update",
                "Verifying application files…",
                "Cancel",
            ],
        ),
    ] {
        for scale in [100, 150] {
            for state in ["idle", "tab", "hover", "press", "progress", "busy"] {
                let progress = matches!(state, "progress" | "busy");
                let (title, body, buttons) = if progress {
                    (labels[4], labels[5], vec![labels[6].to_owned()])
                } else {
                    (
                        labels[0],
                        labels[1],
                        vec![labels[2].to_owned(), labels[3].to_owned()],
                    )
                };
                let mut d = OffscreenDialog::new(
                    XDialogBackend::Fluent,
                    TestAppearance {
                        dark: true,
                        accent_palette: None,
                        accent: None,
                    },
                    scale as f64 / 100.0,
                    if progress {
                        TestKind::Progress
                    } else {
                        TestKind::Message
                    },
                    XDialogOptions {
                        title: "flup".into(),
                        main_instruction: title.into(),
                        message: body.into(),
                        icon: XDialogIcon::Information,
                        icon_source: None,
                        buttons,
                    },
                );
                let pos = d.button_centre(if progress { 0 } else { 1 }).unwrap();
                let click = |pressed| Event::PointerButton {
                    pos,
                    button: PointerButton::Primary,
                    pressed,
                };
                match state {
                    "tab" => d.event(key(Key::Tab, true)),
                    "hover" | "press" => {
                        d.event(Event::PointerMoved(pos));
                        if state == "press" {
                            d.event(click(true))
                        }
                    }
                    "progress" => d.set_progress(TestProgress::Value(0.64)),
                    "busy" => d.set_progress(TestProgress::Indeterminate),
                    _ => (),
                }
                d.render_at(0.02);
                let (w, h, rgba) = d.render_at(0.52);
                let mut png = Vec::new();
                PngEncoder::new(&mut png)
                    .write_image(&rgba, w, h, ExtendedColorType::Rgba8)
                    .unwrap();
                let rects = d.button_rects();
                let tree = d.a11y_dump();
                if !progress {
                    assert!(rects[1][0] < rects[0][0]);
                    if state == "press" {
                        d.event(click(false))
                    } else {
                        d.event(key(Key::Enter, true))
                    }
                    d.render_at(0.55);
                    let expected = if state == "tab" { 0 } else { 1 };
                    assert_eq!(d.result(), Some(XDialogResult::ButtonPressed(expected)));
                }
                frames.push(
                    json!({"lang":lang,"scale":scale,"state":state,"width":w,"height":h,
                    "rects":rects,"tree":tree,"png":STANDARD.encode(png)}),
                );
            }
        }
    }
    let out = Path::new(env!("CARGO_MANIFEST_DIR")).join("frames.json");
    fs::write(out, serde_json::to_vec(&frames).unwrap()).unwrap();
    println!("Captured {} frames with {RENDERER}", frames.len());
}
