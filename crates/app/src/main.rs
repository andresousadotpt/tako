use gpui_platform::application;

fn main() {
    application().run(|cx| {
        gpui_component::init(cx);
        cx.quit();
    });
}
