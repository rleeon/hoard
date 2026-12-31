//! `hoard look`: the name, the cover and the background picked for each game, the same
//! ones the app shows, on every machine of the account.

use std::collections::BTreeMap;

use anyhow::{bail, Result};
use clap::{Args, ValueEnum};
use hoard_core::ipc::{GameLookState, LookPick, Payload, Request};
use hoard_core::wire::LookField;
use serde::Serialize;

use crate::commands::link;
use crate::output;

#[derive(Args)]
pub struct LookArgs {
    /// The game, by its slug (`hoard saves` shows them). Without one, every game with
    /// something picked
    game: Option<String>,
    /// The name to show for it
    #[arg(long, requires = "game")]
    name: Option<String>,
    /// A cover: the link of a picture on Steam, the Microsoft Store, GOG, VNDB or
    /// SteamGridDB. Each machine downloads its own
    #[arg(long, value_name = "LINK", requires = "game")]
    cover: Option<String>,
    /// A background for its page, the same kind of link
    #[arg(long, value_name = "LINK", requires = "game")]
    background: Option<String>,
    /// Go back to what Hoard finds for it
    #[arg(long, value_enum, value_name = "WHAT", requires = "game")]
    reset: Vec<What>,
}

#[derive(Clone, Copy, PartialEq, Eq, ValueEnum)]
enum What {
    Name,
    Cover,
    Background,
}

impl From<What> for LookField {
    fn from(what: What) -> Self {
        match what {
            What::Name => Self::Name,
            What::Cover => Self::Cover,
            What::Background => Self::Background,
        }
    }
}

/// One game with something picked. What is absent is what Hoard finds for it.
#[derive(Default, Serialize)]
struct Row {
    game: String,
    name: Option<String>,
    cover: Option<String>,
    background: Option<String>,
    /// What the phone that plays it calls it.
    phone_app: Option<String>,
    /// This machine shows a picture of the user's own instead of that link.
    cover_is_a_file: bool,
    background_is_a_file: bool,
}

fn rows(looks: Vec<GameLookState>) -> Vec<Row> {
    let mut games: BTreeMap<String, Row> = BTreeMap::new();
    for GameLookState { look, file } in looks {
        if look.value.is_none() && !file {
            continue;
        }
        let row = games.entry(look.game_slug.clone()).or_default();
        row.game = look.game_slug;
        match look.field {
            LookField::Name => row.name = look.value,
            LookField::Cover => (row.cover, row.cover_is_a_file) = (look.value, file),
            LookField::Background => {
                (row.background, row.background_is_a_file) = (look.value, file)
            }
            LookField::App => row.phone_app = look.value,
        }
    }
    games.into_values().collect()
}

pub async fn run(args: LookArgs) -> Result<()> {
    let mut client = link::ensure("look").await?;
    let values = [
        (LookField::Name, args.name),
        (LookField::Cover, args.cover),
        (LookField::Background, args.background),
    ];
    let given = values
        .into_iter()
        .filter_map(|(field, value)| Some((field, LookPick::Value { value: value? })));
    let reset = args.reset.into_iter();
    let picks = given.chain(reset.map(|what| (what.into(), LookPick::Default)));
    // clap has it that a pick comes with its game.
    let slug = args.game.clone().unwrap_or_default();
    for (field, pick) in picks {
        let slug = slug.clone();
        link::ask(&mut client, Request::PickGameLook { slug, field, pick }).await?;
    }
    let Payload::GameLooks { looks } = link::ask(&mut client, Request::GameLooks).await? else {
        bail!("unexpected answer about what is picked for each game");
    };
    let mut rows = rows(looks);
    if let Some(game) = &args.game {
        rows.retain(|row| row.game == *game);
    }
    output::emit(&rows, |rows| print(rows))
}

fn print(rows: &[Row]) {
    if rows.is_empty() {
        println!("Nothing picked: Hoard finds the name and the pictures by itself.");
    }
    for row in rows {
        println!("{}", row.game);
        let picture = |link: &Option<String>, file| match (file, link) {
            (true, _) => Some("a file of yours, on this machine only".to_string()),
            (false, link) => link.clone(),
        };
        let lines = [
            ("name", row.name.clone()),
            ("cover", picture(&row.cover, row.cover_is_a_file)),
            (
                "background",
                picture(&row.background, row.background_is_a_file),
            ),
            ("phone app", row.phone_app.clone()),
        ];
        for (what, value) in lines {
            if let Some(value) = value {
                println!("  {what:<11} {value}");
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use hoard_core::wire::GameLook;

    #[test]
    fn a_game_is_one_row_and_one_given_up_is_none() {
        let look = |slug: &str, field, value: Option<&str>, file| GameLookState {
            look: GameLook {
                game_slug: slug.into(),
                field,
                value: value.map(Into::into),
            },
            file,
        };
        let rows = rows(vec![
            look("larp", LookField::Name, Some("GTA VI"), false),
            look("larp", LookField::Cover, None, true),
            look("hades", LookField::Name, None, false),
        ]);
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].name.as_deref(), Some("GTA VI"));
        assert!(rows[0].cover_is_a_file);
    }
}
