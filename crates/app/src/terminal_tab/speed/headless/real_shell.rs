use super::*;
use crate::real_takod::RealTakod;

#[test]
#[ignore = "measures a release build with macOS's fonts: run with make check-terminal"]
fn a_key_shows_in_time_with_a_real_shell() {
    let takod = RealTakod::start();
    let folder = takod.folder("api");
    let session = takod.open_session(folder.clone());
    let mut cx = headless(takod.connector());
    let window = cx
        .open_window(size(px(SCREEN_WIDTH), px(SCREEN_HEIGHT)), |window, cx| {
            window.activate_window();
            let connection = shell::connection(cx);
            cx.new(|cx| TerminalTab::shown_alone(connection, session, cx))
        })
        .expect("can't open the headless window");
    let tab = cx.update(|cx| window.entity(cx)).unwrap();
    let measuring =
        cx.update(|cx| cx.spawn(async move |cx| measure(tab, window.into(), folder, cx).await));
    let speed = wait_for(measuring, &mut cx).unwrap();
    println!(
        "Attach to the first frame: {:.1} ms",
        milliseconds(speed.attach)
    );
    let in_time = [
        report("Key press to screen, zsh", &speed.quiet),
        report(
            "Key press to screen, zsh next to a log",
            &speed.next_to_a_log,
        ),
    ];
    assert_eq!(in_time, [true, true], "a key took 16 ms or more");
}
