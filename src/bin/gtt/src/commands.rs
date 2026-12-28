use crate::{
    action::{ComponentAction, PatternSlot},
    tracker::PATTERN_BEATS,
};

pub struct Command {
    pub name: &'static str,
    pub aliases: &'static [&'static str],
    pub args: &'static str,
    pub description: &'static str,
    parse: fn(Option<&str>) -> Option<ComponentAction>,
}

impl Command {
    pub fn names(&self) -> impl Iterator<Item = &'static str> {
        std::iter::once(self.name).chain(self.aliases.iter().copied())
    }
}

pub static COMMANDS: &[Command] = &[
    Command {
        name: "copyp",
        aliases: &["cp"],
        args: "[N]",
        description: "copy active pattern, optionally to index N (-1 for end)",
        parse: |arg| parse_insert_slot(arg).map(ComponentAction::PatternCopy),
    },
    Command {
        name: "delete",
        aliases: &["d"],
        args: "[N]",
        description: "cut selected beat, or N beats",
        parse: |arg| parse_row_count(arg).map(ComponentAction::DeleteBeats),
    },
    Command {
        name: "deletep",
        aliases: &["dp"],
        args: "",
        description: "delete active pattern after confirmation",
        parse: |arg| no_arg(arg, ComponentAction::OpenPatternDeleteConfirm),
    },
    Command {
        name: "deletev",
        aliases: &["dv"],
        args: "[N]",
        description: "cut selected voice, or N beats of it",
        parse: |arg| parse_row_count(arg).map(ComponentAction::DeleteVoiceBeats),
    },
    Command {
        name: "double",
        aliases: &[],
        args: "",
        description: "insert empty beat after every beat",
        parse: |arg| no_arg(arg, ComponentAction::DoubleBeats),
    },
    Command {
        name: "envelope",
        aliases: &[],
        args: "",
        description: "open envelope editor",
        parse: |arg| no_arg(arg, ComponentAction::OpenEnvelopeEditor(0)),
    },
    Command {
        name: "export",
        aliases: &["exp"],
        args: "",
        description: "export track",
        parse: |arg| no_arg(arg, ComponentAction::ExportDirect),
    },
    Command {
        name: "instrument",
        aliases: &[],
        args: "",
        description: "open instrument editor",
        parse: |arg| no_arg(arg, ComponentAction::OpenInstrumentEditor(0)),
    },
    Command {
        name: "m",
        aliases: &[],
        args: "",
        description: "toggle mute on selected voice channel",
        parse: |arg| no_arg(arg, ComponentAction::ToggleMuteChannel),
    },
    Command {
        name: "movep",
        aliases: &["mp"],
        args: "N",
        description: "move active pattern to index N (-1 for end)",
        parse: |arg| parse_pattern_slot(arg?).map(ComponentAction::PatternMove),
    },
    Command {
        name: "mute",
        aliases: &[],
        args: "",
        description: "mute active voice channel",
        parse: |arg| no_arg(arg, ComponentAction::MuteChannel),
    },
    Command {
        name: "newp",
        aliases: &["np"],
        args: "[N]",
        description: "create empty pattern, optionally at index N (-1 for end)",
        parse: |arg| parse_insert_slot(arg).map(ComponentAction::PatternNew),
    },
    Command {
        name: "paste",
        aliases: &["p"],
        args: "",
        description: "insert clipboard contents below the selected row",
        parse: |arg| no_arg(arg, ComponentAction::PasteBelow),
    },
    Command {
        name: "Paste",
        aliases: &["P"],
        args: "",
        description: "insert clipboard contents above the selected row",
        parse: |arg| no_arg(arg, ComponentAction::PasteAbove),
    },
    Command {
        name: "pastev",
        aliases: &["pv"],
        args: "",
        description: "paste clipboard over the selected voice(s)",
        parse: |arg| no_arg(arg, ComponentAction::PasteVoiceBeats),
    },
    Command {
        name: "play",
        aliases: &[],
        args: "",
        description: "toggle playback from the selected row",
        parse: |arg| no_arg(arg, ComponentAction::Play),
    },
    Command {
        name: "pn",
        aliases: &[],
        args: "[N]",
        description: "go to next pattern, or N/-N patterns forward/back",
        parse: |arg| match arg {
            None => Some(ComponentAction::PatternNext),
            Some(arg) => parse_pattern_offset(arg).map(ComponentAction::PatternGoTo),
        },
    },
    Command {
        name: "pp",
        aliases: &[],
        args: "",
        description: "go to the previous pattern",
        parse: |arg| no_arg(arg, ComponentAction::PatternPrev),
    },
    Command {
        name: "quit",
        aliases: &["q"],
        args: "",
        description: "quit the application",
        parse: |arg| no_arg(arg, ComponentAction::Quit),
    },
    Command {
        name: "solo",
        aliases: &["s"],
        args: "",
        description: "mute all other channels, or unmute all if already soloed",
        parse: |arg| no_arg(arg, ComponentAction::SoloChannel),
    },
    Command {
        name: "triple",
        aliases: &[],
        args: "",
        description: "insert two empty beats after every beat",
        parse: |arg| no_arg(arg, ComponentAction::TripleBeats),
    },
    Command {
        name: "unmute",
        aliases: &[],
        args: "",
        description: "unmute selected voice channel",
        parse: |arg| no_arg(arg, ComponentAction::UnmuteChannel),
    },
    Command {
        name: "write",
        aliases: &["w"],
        args: "",
        description: "save changes to file",
        parse: |arg| no_arg(arg, ComponentAction::SaveFile),
    },
    Command {
        name: "write-quit",
        aliases: &["wq"],
        args: "",
        description: "save changes to file and quit",
        parse: |arg| no_arg(arg, ComponentAction::SaveAndQuit),
    },
    Command {
        name: "yank",
        aliases: &["y"],
        args: "[N]",
        description: "copy the selected beat, or N beats",
        parse: |arg| parse_row_count(arg).map(ComponentAction::YankBeats),
    },
    Command {
        name: "yankv",
        aliases: &["yv", "yankovic", "weirdal"],
        args: "[N]",
        description: "copy selected voice, or N beats of it",
        parse: |arg| parse_row_count(arg).map(ComponentAction::YankVoiceBeats),
    },
    Command {
        name: "zap",
        aliases: &[],
        args: "",
        description: "clear the active pattern",
        parse: |arg| no_arg(arg, ComponentAction::PatternZap),
    },
];

pub fn find_command(name: &str) -> Option<&'static Command> {
    COMMANDS.iter().find(|c| c.names().any(|n| n == name))
}

pub fn parse_command(input: &str) -> Option<ComponentAction> {
    let mut parts = input.split_whitespace();
    let command = find_command(parts.next()?)?;
    let arg = parts.next();
    if parts.next().is_some() {
        return None;
    }
    (command.parse)(arg)
}

fn no_arg(arg: Option<&str>, action: ComponentAction) -> Option<ComponentAction> {
    arg.is_none().then_some(action)
}

fn parse_hex(arg: &str) -> Option<usize> {
    let digits = arg
        .strip_prefix("0x")
        .or(arg.strip_prefix("0X"))
        .unwrap_or(arg);
    if !digits.chars().all(|c| c.is_ascii_hexdigit()) {
        return None;
    }
    usize::from_str_radix(digits, 16).ok()
}

fn parse_row_count(arg: Option<&str>) -> Option<usize> {
    let count = arg.map_or(Some(1), parse_hex)?;
    (1..=PATTERN_BEATS).contains(&count).then_some(count)
}

fn parse_pattern_offset(arg: &str) -> Option<isize> {
    match arg.strip_prefix('-') {
        Some(rest) => parse_hex(rest)?.try_into().ok().map(|n: isize| -n),
        None => parse_hex(arg)?.try_into().ok(),
    }
}

fn parse_pattern_slot(arg: &str) -> Option<PatternSlot> {
    if arg == "-1" {
        return Some(PatternSlot::End);
    }
    parse_hex(arg).map(PatternSlot::At)
}

fn parse_insert_slot(arg: Option<&str>) -> Option<PatternSlot> {
    arg.map_or(Some(PatternSlot::AfterCurrent), parse_pattern_slot)
}
