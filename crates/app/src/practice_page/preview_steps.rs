use gpui::{Context, Window};
use tako_protocol::practice::{ItemRef, SetAside};

use super::{Card, Field, Popover, PracticePage};

impl PracticePage {
    pub fn do_in_a_preview(
        &mut self,
        step: &str,
        window: &mut Window,
        cx: &mut Context<PracticePage>,
    ) {
        let mut words = step.splitn(3, ' ');
        let does = words.next().unwrap_or_default();
        let name = words.next().unwrap_or_default();
        let rest = words.next().unwrap_or_default();
        if does == "filter" {
            self.filter_is_open = true;
            return cx.notify();
        }
        let item = self.item_named(name);
        match does {
            "flip" => self.flip(&item, cx),
            "pick" => self.pick(&item, rest.parse().expect("a place"), window, cx),
            "check" => self.check(&item, window, cx),
            "write" => {
                self.write(&item, rest, window, cx);
                self.check(&item, window, cx);
            }
            "run" => {
                self.write(&item, rest, window, cx);
                let open = self.card(&item).and_then(Card::open);
                open.expect("the card is open").is_sending = true;
                cx.notify();
            }
            "too-hard" => self.set_aside(&item, SetAside::TooHard, cx),
            "flag" => self.set_aside(&item, SetAside::Flagged, cx),
            "read-this" => self.show_popover(&item, Popover::ReadThis, cx),
            "source" => self.show_popover(&item, Popover::Source, cx),
            "open-drill" => self.open_the_editor(&item, window, cx),
            "drill" => {
                let (seconds, text) = rest.split_once(' ').expect("the seconds and your code");
                let seconds = seconds.parse().expect("the seconds you spent");
                self.write_in_a_drill(&item, seconds, text, window, cx);
            }
            "end-drill" => self.end_a_drill(&item, rest, window, cx),
            _ => panic!("no step is named {does}"),
        }
    }

    fn item_named(&self, name: &str) -> ItemRef {
        let mut items = self.cards.iter().map(|card| &card.item.item);
        let item = items.find(|item| item.name == name);
        item.expect("the page has the item").clone()
    }

    fn write(
        &mut self,
        item: &ItemRef,
        text: &str,
        window: &mut Window,
        cx: &mut Context<PracticePage>,
    ) {
        let open = self.card(item).and_then(Card::open);
        match open.and_then(|open| open.field.clone()) {
            Some(Field::Words(field)) => field.update(cx, |field, cx| {
                field.set_value(text.to_string(), window, cx)
            }),
            Some(Field::Gap(field)) => field.update(cx, |field, cx| {
                field.set_value(text.to_string(), window, cx)
            }),
            None => panic!("the item has no field"),
        }
    }
}
