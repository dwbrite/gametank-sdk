use std::path::Path;

use ratatui::{
    Frame,
    crossterm::event::{Event, KeyCode, KeyEvent, KeyEventKind},
    layout::{Alignment, Constraint, Direction, Layout, Rect},
    style::{Style, Stylize},
    text::Line,
    widgets::{Block, Borders},
};

use crate::{
    action::ComponentAction,
    component::Component,
    components::{ControlDeck, pattern_editor::PatternEditor},
    file::{TrackerFile, TuningData},
    scheme::SCHEME,
    tracker::{
        BeatRow, PATTERN_TABLE_WIDTH, VoiceBeat, clear_voice_rows, delete_rows, paste_rows,
        paste_voice_rows, remap_jump_targets, row_after_spreading, spread_rows, yank_rows,
        yank_voice_rows,
    },
    validation::ValidationError,
};

const MAX_FILE_NAME_LEN: usize = 32;

#[derive(Clone, Copy, PartialEq, Eq)]
enum AppFocus {
    ControlDeck,
    PatternEditor,
}

impl AppFocus {
    fn next(self) -> Self {
        match self {
            AppFocus::ControlDeck => AppFocus::PatternEditor,
            AppFocus::PatternEditor => AppFocus::ControlDeck,
        }
    }
}

pub struct TrackerContainer {
    active_focus: AppFocus,
    control_deck: ControlDeck,
    file_name: String,
    pattern_editor: PatternEditor,
}

impl TrackerContainer {
    pub fn init(file: &TrackerFile, path: &Path) -> Self {
        let control_deck = ControlDeck::init();
        let mut pattern_editor = PatternEditor::init();
        pattern_editor.set_tuning(file.tuning.clone());
        let mut tc = TrackerContainer {
            control_deck,
            file_name: display_file_name(path),
            pattern_editor,
            active_focus: AppFocus::ControlDeck,
        };
        tc.update_tuning_context(&file.tuning);
        tc
    }

    pub fn pattern_idx(&self) -> u8 {
        self.pattern_editor.pattern_idx
    }

    pub fn set_pattern_idx(&mut self, idx: u8) {
        self.pattern_editor.pattern_idx = idx;
        self.pattern_editor.sel_x = 2;
        self.pattern_editor.sel_y = 0;
    }

    pub fn clamp_selection(&mut self, file: &TrackerFile) {
        self.pattern_editor.clamp_selection(file);
    }

    pub fn set_playing(&mut self, playing: bool) {
        self.control_deck.playing = playing;
        self.pattern_editor.playing = playing;
    }

    pub fn set_validation_errors(&mut self, errors: &[ValidationError]) {
        self.control_deck.set_validation_errors(errors);
        self.pattern_editor.set_validation_errors(errors);
    }

    pub fn mark_export_success(&mut self) {
        self.control_deck.mark_export_success();
    }

    pub fn current_row(&self) -> u8 {
        self.pattern_editor.sel_y
    }

    pub fn set_current_row(&mut self, row: u8) {
        self.pattern_editor.sel_y = row;
    }

    pub fn is_editing_field(&self) -> bool {
        self.active_focus == AppFocus::ControlDeck && self.control_deck.editing
    }

    pub fn accepts_hotkeys(&self) -> bool {
        !self.is_editing_field() && !self.pattern_editor.is_popup_open()
    }

    /// Cuts `count` rows from the selected row. Returns the removed rows.
    pub fn delete_beats(&mut self, file: &mut TrackerFile, count: usize) -> Option<Vec<BeatRow>> {
        let idx = self.pattern_idx();
        let beats = file.beats_for(idx);
        let (removed, new_beats) = delete_rows(
            file.current_pattern_mut(idx),
            beats,
            self.current_row(),
            count,
        )?;
        file.set_beats_for(idx, new_beats);
        self.pattern_editor.end_cell_edit();
        Some(removed)
    }

    pub fn spread_beats(&mut self, file: &mut TrackerFile, factor: u8) {
        let idx = self.pattern_idx();
        let beats = file.beats_for(idx);
        let Some(new_beats) = spread_rows(file.current_pattern_mut(idx), beats, factor) else {
            return;
        };
        file.set_beats_for(idx, new_beats);
        remap_jump_targets(&mut file.patterns, idx, |target| {
            if target < beats {
                row_after_spreading(beats, target, factor)
            } else {
                target
            }
        });
        self.set_current_row(row_after_spreading(beats, self.current_row(), factor));
        self.pattern_editor.end_cell_edit();
    }

    /// Copies `count` rows from the selected row.
    pub fn yank_beats(&self, file: &TrackerFile, count: usize) -> Option<Vec<BeatRow>> {
        let idx = self.pattern_idx();
        yank_rows(
            file.current_pattern(idx),
            file.beats_for(idx),
            self.current_row(),
            count,
        )
    }

    pub fn yank_voice_beats(&self, file: &TrackerFile, count: usize) -> Option<Vec<VoiceBeat>> {
        let ch = self.active_channel()?;
        let idx = self.pattern_idx();
        yank_voice_rows(
            file.current_pattern(idx),
            file.beats_for(idx),
            ch,
            self.current_row(),
            count,
        )
    }

    pub fn delete_voice_beats(
        &mut self,
        file: &mut TrackerFile,
        count: usize,
    ) -> Option<Vec<VoiceBeat>> {
        let rows = self.yank_voice_beats(file, count)?;
        let ch = self.active_channel()?;
        let idx = self.pattern_idx();
        let beats = file.beats_for(idx);
        clear_voice_rows(
            file.current_pattern_mut(idx),
            beats,
            ch,
            self.current_row(),
            count,
        );
        self.pattern_editor.end_cell_edit();
        Some(rows)
    }

    pub fn paste_voice_beats(&mut self, file: &mut TrackerFile, clip: &[VoiceBeat]) {
        let Some(ch) = self.active_channel() else {
            return;
        };
        let idx = self.pattern_idx();
        let beats = file.beats_for(idx);
        paste_voice_rows(
            file.current_pattern_mut(idx),
            beats,
            ch,
            self.current_row(),
            clip,
        );
        self.pattern_editor.end_cell_edit();
    }

    /// Inserts `clip` above or below the selected row.
    pub fn paste_beats(&mut self, file: &mut TrackerFile, clip: &[BeatRow], below: bool) {
        let idx = self.pattern_idx();
        let beats = file.beats_for(idx);
        let row = self.current_row();
        let at = if below { (row + 1).min(beats) } else { row };
        if let Some(new_beats) = paste_rows(file.current_pattern_mut(idx), beats, at, clip) {
            file.set_beats_for(idx, new_beats);
            self.pattern_editor.end_cell_edit();
        }
    }

    pub fn apply_tuning(&mut self, tuning: &TuningData) {
        self.pattern_editor.set_tuning(tuning.clone());
        self.update_tuning_context(tuning);
    }

    pub fn active_channel(&self) -> Option<usize> {
        self.pattern_editor.active_channel()
    }

    pub fn is_channel_muted(&self, ch: usize) -> bool {
        self.pattern_editor.is_channel_muted(ch)
    }

    pub fn set_channel_muted(&mut self, ch: usize, muted: bool) {
        self.pattern_editor.set_channel_muted(ch, muted);
    }

    pub fn channel_count(&self) -> usize {
        self.pattern_editor.channel_count()
    }

    pub fn solo_channel(&mut self, ch: usize) {
        self.pattern_editor.solo_channel(ch);
    }

    fn update_tuning_context(&mut self, tuning: &TuningData) {
        let scale_size = tuning.scale.len();
        let note_count = tuning.notes.len();
        let note_keys: Vec<&String> = tuning.notes.keys().collect();
        let assigned_indices = tuning
            .key_assignments
            .keys()
            .filter_map(|note| note_keys.iter().position(|k| *k == note))
            .collect();
        self.control_deck
            .set_tuning_context(scale_size, note_count, assigned_indices);
    }

    fn bubble_actions(&mut self, actions: Vec<ComponentAction>) -> Vec<ComponentAction> {
        let mut bubbled = Vec::new();
        for action in actions {
            match action {
                ComponentAction::RequestFocus => {
                    self.active_focus = AppFocus::ControlDeck;
                }
                other => bubbled.push(other),
            }
        }
        bubbled
    }
}

impl Component for TrackerContainer {
    fn update(&mut self, events: Vec<Event>, file: &mut TrackerFile) -> Vec<ComponentAction> {
        self.control_deck
            .set_pattern_info(self.pattern_editor.pattern_idx, file.patterns.len());
        let mut actions_out = Vec::new();
        let mut keyboard_pass: Vec<Event> = Vec::with_capacity(events.len());
        let mut mouse_pass: Vec<Event> = Vec::new();

        for e in events {
            match &e {
                Event::Key(KeyEvent {
                    code: KeyCode::Tab,
                    kind: KeyEventKind::Press,
                    ..
                }) => {
                    if self.active_focus == AppFocus::ControlDeck {
                        let actions = self.control_deck.blur_all(file);
                        actions_out.extend(self.bubble_actions(actions));
                    }
                    self.active_focus = self.active_focus.next();
                }
                Event::Key(KeyEvent {
                    code: KeyCode::Char(' '),
                    kind: KeyEventKind::Press,
                    ..
                }) if !(self.active_focus == AppFocus::ControlDeck
                    && self.control_deck.editing) =>
                {
                    actions_out.push(ComponentAction::Play);
                }
                Event::Mouse(_) => mouse_pass.push(e),
                _ => keyboard_pass.push(e),
            }
        }

        if !mouse_pass.is_empty() {
            let mut pe_focus = false;
            for e in &mouse_pass {
                if self.pattern_editor.on_mouse_event(e) {
                    pe_focus = true;
                }
            }
            let actions = self.control_deck.update(mouse_pass, file);
            let got_focus = actions
                .iter()
                .any(|a| matches!(a, ComponentAction::RequestFocus));
            if got_focus {
                self.active_focus = AppFocus::ControlDeck;
            } else if pe_focus {
                self.active_focus = AppFocus::PatternEditor;
            }
            actions_out.extend(self.bubble_actions(actions));
        }

        match self.active_focus {
            AppFocus::ControlDeck => {
                let actions = self.control_deck.update(keyboard_pass, file);
                actions_out.extend(self.bubble_actions(actions));
            }
            AppFocus::PatternEditor => {
                let actions = self.pattern_editor.update(keyboard_pass, file);
                actions_out.extend(self.bubble_actions(actions));
            }
        }

        self.pattern_editor
            .set_transpose(self.control_deck.get_transpose());

        actions_out
    }

    fn render(&mut self, frame: &mut Frame, area: Rect, file: &TrackerFile) {
        self.control_deck
            .set_pattern_info(self.pattern_editor.pattern_idx, file.patterns.len());
        let layout = Layout::default()
            .direction(Direction::Vertical)
            .constraints(vec![
                Constraint::Length(1),
                Constraint::Length(8),
                Constraint::Fill(1),
            ])
            .split(area);

        let header_area = layout[0];
        let deck_area = layout[1];
        let editor_area = layout[2];

        let header = Block::new()
            .bg(SCHEME.true_dark_color(SCHEME.black[3]))
            .borders(Borders::TOP)
            .title(" Gametank GO! | TRACKER ")
            .title_alignment(Alignment::Center)
            .italic()
            .fg(SCHEME.orange[3]);

        let background = Block::new().bg(SCHEME.true_dark_color(SCHEME.black[0]));

        frame.render_widget(header, header_area);
        frame.render_widget(
            Line::from(format!(" {}", self.file_name)).right_aligned(),
            header_area.centered_horizontally(Constraint::Length(PATTERN_TABLE_WIDTH)),
        );
        self.control_deck.render(frame, deck_area, file);
        frame.render_widget(background, editor_area);
        self.pattern_editor.render(frame, editor_area, file);

        let focused_area = match self.active_focus {
            AppFocus::ControlDeck => deck_area,
            AppFocus::PatternEditor => editor_area,
        };
        render_focus_indicator(frame, focused_area);

        self.pattern_editor.render_popup(frame, area);
    }
}

fn display_file_name(path: &Path) -> String {
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    if name.chars().count() <= MAX_FILE_NAME_LEN {
        return name;
    }
    name.chars()
        .take(MAX_FILE_NAME_LEN - 1)
        .chain(['…'])
        .collect()
}

fn render_focus_indicator(frame: &mut Frame, area: Rect) {
    let style = Style::new().fg(SCHEME.red[3]);
    let left_x = area.x.saturating_sub(1) + (area.width.saturating_sub(PATTERN_TABLE_WIDTH)) / 2;
    let right_x = left_x + PATTERN_TABLE_WIDTH.min(area.width);
    let buf = frame.buffer_mut();
    for y in area.y..area.bottom() {
        buf.set_string(left_x, y, "│", style);
        if right_x > left_x {
            buf.set_string(right_x, y, "│", style);
        }
    }
}
