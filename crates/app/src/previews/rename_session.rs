use super::*;

const YOUR_TITLE: &str = "Retry sync writes";

#[derive(Clone, Copy)]
enum Shown {
    Opened,
    Typed(&'static str),
    Failed,
}

fn render_renaming(mode: ThemeMode, shown: Shown) -> Picture {
    let mut cx = headless_app();
    let takod = sample_takod();
    takod.set_settings_file(appearance_setting(mode));
    let full = RpcError::internal("No space left on device".to_string());
    takod.fail_with(method::SESSION_RENAME, full);
    let connector: Arc<dyn Connector> = Arc::new(FakeConnector::new(takod.clone(), true));
    cx.update(|cx| shell::set_up(connector, Rc::new(|_| {}), cx));
    cx.run_until_parked();
    let window = cx
        .open_window(size(px(SCREEN_WIDTH), px(SCREEN_HEIGHT)), |window, cx| {
            let connection = shell::connection(cx);
            cx.new(|cx| Workspace::new(connection, window, cx))
        })
        .expect("can't open the headless window");
    cx.run_until_parked();
    cx.update(|cx| {
        window.update(cx, |workspace, window, cx| {
            workspace.select(Screen::session().selection, cx);
            let renaming = workspace.renaming().clone();
            renaming.update(cx, |rename, cx| {
                rename.open(&SessionId(SAMPLE_SESSION.to_string()), window, cx);
                match shown {
                    Shown::Opened => {}
                    Shown::Typed(title) => rename.type_text(title, window, cx),
                    Shown::Failed => rename.type_text(YOUR_TITLE, window, cx),
                }
            })
        })
    })
    .expect("can't rename in the window");
    cx.run_until_parked();
    if let Shown::Failed = shown {
        cx.update(|cx| {
            window.update(cx, |workspace, window, cx| {
                let renaming = workspace.renaming().clone();
                renaming.update(cx, |rename, cx| rename.save(window, cx))
            })
        })
        .expect("can't save in the window");
        cx.run_until_parked();
    }
    let image = cx
        .capture_screenshot(window.into())
        .expect("can't render the window");
    Picture {
        width: image.width(),
        height: image.height(),
        pixels: image.into_raw(),
    }
}

#[test]
#[ignore = "renders with Metal and macOS's fonts: run with make previews"]
fn rename_session_screens() {
    let folder = output_folder();
    let states = [
        ("opened", Shown::Opened),
        ("empty", Shown::Typed("")),
        ("failed", Shown::Failed),
    ];
    for (state, shown) in states {
        for (theme, mode) in [("light", ThemeMode::Light), ("dark", ThemeMode::Dark)] {
            let picture = render_renaming(mode, shown);
            let name = format!("203-rename-session-{state}-{theme}.png");
            write_png(&picture, &folder.join(name));
        }
    }
}
