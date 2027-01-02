use std::ffi::OsStr;
use std::io;

use tako_protocol::bot::BotWebhook;
use tako_protocol::bot::setup::new_webhook_secret;

use super::run::{pick, say};
use crate::Cli;
use crate::connect::{connect, say_hello};
use crate::failure::Failure;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Secret {
    Keep,
    Replace,
}

pub fn show(cli: &mut Cli, name: &OsStr, secret: Secret) -> Result<(), Failure> {
    let client = connect(cli)?;
    say_hello(&client)?;
    let listed = client.list_bots()?.bots;
    let bot = pick(&listed, name, &cli.current_folder)?;
    let name = &bot.id.name;
    let Some(webhook) = &bot.webhook else {
        let message = format!("{name} has no webhook trigger, or it's off.");
        return Err(Failure::new(message));
    };
    let new = match secret {
        Secret::Keep if webhook.has_secret => None,
        _ => Some(new_webhook_secret().map_err(cant_make_one)?),
    };
    if let Some(new) = &new {
        client.set_secret(&webhook.secret, new)?;
    }
    say(cli, &how_to_set_up(name, webhook, new.as_deref()))
}

fn cant_make_one(error: io::Error) -> Failure {
    Failure::new(format!("Can't make a secret: {error}"))
}

fn how_to_set_up(name: &str, webhook: &BotWebhook, new_secret: Option<&str>) -> String {
    let secret = match new_secret {
        Some(secret) => format!("{secret}\n              tako can't show it again."),
        None => {
            format!("set. For a new one, run `tako bot webhook {name} --new-secret`.")
        }
    };
    let problem = webhook.cant_listen.as_ref();
    let problem = problem.map_or_else(String::new, |why| format!("\n{why}\n"));
    format!(
        "Address:      {}\nSecret:       {secret}\nContent type: application/json\n{problem}\nPoint your tunnel at this address. Then add a webhook in your GitHub repo, with your\ntunnel's address and the same path, this secret, and this content type.\n",
        webhook.url
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn webhook() -> BotWebhook {
        BotWebhook {
            url: "http://127.0.0.1:47130/github/ab12".to_string(),
            secret: "bot-webhook-ab12".to_string(),
            has_secret: true,
            cant_listen: None,
            reached: None,
        }
    }

    #[test]
    fn a_secret_shows_only_when_its_new() {
        let old = how_to_set_up("triage", &webhook(), None);
        assert!(old.starts_with("Address:      http://127.0.0.1:47130/github/ab12\n"));
        assert!(old.contains("Secret:       set. For a new one"), "{old}");
        let new = how_to_set_up("triage", &webhook(), Some("sample"));
        assert!(new.contains("Secret:       sample\n"), "{new}");
    }

    #[test]
    fn a_port_in_use_shows_too() {
        let blocked = BotWebhook {
            cant_listen: Some("Port 47130 is in use.".to_string()),
            ..webhook()
        };
        assert!(how_to_set_up("triage", &blocked, None).contains("\nPort 47130 is in use.\n"));
    }
}
