use std::cmp::Reverse;

use nucleo_matcher::{
    Config, Matcher, Utf32Str,
    pattern::{AtomKind, CaseMatching, Normalization, Pattern},
};
use rat_widget::text::HasScreenCursor;
use rat_widget::text_input::{TextInput, TextInputState, handle_events};
use ratatui::{
    Frame,
    crossterm::event::{Event, KeyCode, KeyEvent, KeyEventKind},
    layout::Rect,
    style::Style,
    text::{Line, Span},
    widgets::{Block, Clear},
};

use crate::{
    action::ComponentAction,
    commands::{COMMANDS, Command, find_command, parse_command},
    component::Component,
    file::TrackerFile,
    scheme::SCHEME,
    tracker::PATTERN_TABLE_WIDTH,
};

const MAX_MATCHES: usize = 4;
const COLUMN_GAP: u16 = 2;

struct Match {
    command: &'static Command,
    name: &'static str,
    indices: Vec<u32>,
}

pub struct CommandPalette {
    input: TextInputState,
    matcher: Matcher,
    matches: Vec<Match>,
    selected: Option<usize>,
    typed: String,
}

impl CommandPalette {
    pub fn init() -> Self {
        let mut config = Config::DEFAULT;
        config.prefer_prefix = true;
        Self {
            input: TextInputState::new_focused(),
            matcher: Matcher::new(config),
            matches: Vec::new(),
            selected: None,
            typed: String::new(),
        }
    }

    pub fn height(&self) -> u16 {
        self.matches.len() as u16 + 1
    }

    fn execute(&mut self) -> Vec<ComponentAction> {
        let mut actions = vec![ComponentAction::CloseModal];
        actions.extend(parse_command(self.input.text()));
        self.reset();
        actions
    }

    fn reset(&mut self) {
        self.input.set_value("");
        self.update_matches();
    }

    fn update_matches(&mut self) {
        self.typed = self.input.text().to_string();
        self.selected = None;
        let typed = self.typed.trim_start();
        self.matches = if typed.is_empty() {
            Vec::new()
        } else if let Some((name, _)) = typed.split_once(char::is_whitespace) {
            find_command(name)
                .map(|command| Match {
                    command,
                    name: command.name,
                    indices: Vec::new(),
                })
                .into_iter()
                .collect()
        } else {
            search(&mut self.matcher, typed)
        };
    }

    fn cycle(&mut self, forward: bool) {
        let typing_args = self.typed.trim_start().contains(char::is_whitespace);
        if self.matches.is_empty() || typing_args {
            return;
        }
        let last = self.matches.len() - 1;
        self.selected = match (self.selected, forward) {
            (None, true) => Some(0),
            (None, false) => Some(last),
            (Some(i), true) => (i < last).then_some(i + 1),
            (Some(i), false) => i.checked_sub(1),
        };
        let text = match self.selected.map(|i| self.matches[i].command) {
            None => self.typed.clone(),
            Some(command) if command.args.is_empty() => command.name.to_string(),
            Some(command) => format!("{} ", command.name),
        };
        self.input.set_value(text);
        self.input.move_to_line_end(false);
    }
}

fn search(matcher: &mut Matcher, query: &str) -> Vec<Match> {
    let pattern = Pattern::new(
        query,
        CaseMatching::Smart,
        Normalization::Smart,
        AtomKind::Fuzzy,
    );
    let mut ranked: Vec<_> = COMMANDS
        .iter()
        .filter_map(|command| {
            command
                .names()
                .filter_map(|name| {
                    let mut indices = Vec::new();
                    let haystack = Utf32Str::Ascii(name.as_bytes());
                    let score = pattern.indices(haystack, matcher, &mut indices)?;
                    let rank = (name != query, Reverse(score), name.len());
                    Some((
                        rank,
                        Match {
                            command,
                            name,
                            indices,
                        },
                    ))
                })
                .min_by_key(|(rank, _)| *rank)
        })
        .collect();
    ranked.sort_by_key(|(rank, _)| *rank);
    ranked.truncate(MAX_MATCHES);
    ranked.into_iter().map(|(_, found)| found).collect()
}

fn usage_line(found: &Match) -> Line<'static> {
    let mut spans = name_spans(found, found.command.name);
    if !found.command.args.is_empty() {
        spans.push(Span::from(format!(" {}", found.command.args)));
    }
    for (i, alias) in found.command.aliases.iter().enumerate() {
        spans.push(Span::from(if i == 0 { " (" } else { ", " }));
        spans.extend(name_spans(found, alias));
    }
    if !found.command.aliases.is_empty() {
        spans.push(Span::from(")"));
    }
    Line::from(spans)
}

fn name_spans(found: &Match, name: &'static str) -> Vec<Span<'static>> {
    let matched = Style::new().fg(SCHEME.white[3]).bold();
    name.char_indices()
        .map(|(i, c)| {
            let is_match = name == found.name && found.indices.contains(&(i as u32));
            let style = if is_match { matched } else { Style::new() };
            Span::styled(c.to_string(), style)
        })
        .collect()
}

impl Component for CommandPalette {
    fn update(&mut self, events: Vec<Event>, _file: &mut TrackerFile) -> Vec<ComponentAction> {
        let mut actions = Vec::new();
        for event in &events {
            if let Event::Key(KeyEvent {
                code,
                kind: KeyEventKind::Press,
                ..
            }) = event
            {
                match code {
                    KeyCode::Esc => {
                        self.reset();
                        actions.push(ComponentAction::CloseModal);
                        break;
                    }
                    KeyCode::Enter => {
                        actions.extend(self.execute());
                        break;
                    }
                    KeyCode::Tab | KeyCode::BackTab => {
                        self.cycle(*code == KeyCode::Tab);
                        continue;
                    }
                    _ => {}
                }
            }
            let before = self.input.text().to_string();
            handle_events(&mut self.input, true, event);
            if self.input.text() != before {
                self.update_matches();
            }
        }
        actions
    }

    fn render(&mut self, frame: &mut Frame, area: Rect, _file: &TrackerFile) {
        let bg = SCHEME.true_dark_color(SCHEME.gray[1]);
        let style = Style::new().bg(bg).fg(SCHEME.white[3]);

        frame.render_widget(Clear, area);
        frame.render_widget(Block::new().style(style), area);

        let input_width = PATTERN_TABLE_WIDTH.min(area.width);
        let input_x = area.x + (area.width.saturating_sub(input_width)) / 2;
        let input_area = Rect {
            x: input_x + 1,
            y: area.bottom().saturating_sub(1),
            width: input_width,
            height: 1,
        };

        let usages: Vec<_> = self.matches.iter().map(usage_line).collect();
        let usage_width = usages.iter().map(Line::width).max().unwrap_or(0) as u16;
        for (i, (usage, found)) in usages.into_iter().zip(&self.matches).enumerate() {
            let y = area.y + i as u16;
            if y >= input_area.y {
                break;
            }
            let row_bg = if self.selected == Some(i) {
                SCHEME.gray[0]
            } else {
                bg
            };
            let row_style = Style::new().bg(row_bg).fg(SCHEME.white[0]);
            let row = Rect {
                y,
                height: 1,
                ..area
            };
            frame.render_widget(Block::new().style(row_style), row);
            frame.render_widget(usage, Rect { y, ..input_area });
            frame.render_widget(
                Span::from(found.command.description),
                Rect {
                    x: input_area.x + usage_width + COLUMN_GAP,
                    y,
                    ..input_area
                },
            );
        }

        frame.render_widget(
            Span::from(":"),
            Rect {
                x: input_x,
                ..input_area
            },
        );
        let widget = TextInput::new().style(style);
        frame.render_stateful_widget(widget, input_area, &mut self.input);

        if let Some((cx, cy)) = self.input.screen_cursor() {
            frame.set_cursor_position((cx, cy));
        }
    }
}
