use crate::scan::{ExpandedScan, ExpandedScanEntry};
use crate::util::Bytes;
use anyhow::Result;
use crossterm::event::{self, Event, KeyCode, KeyEvent};
use jiff::Timestamp;
use jiff::tz::TimeZone;
use ratatui::layout::Constraint;
use ratatui::style::Style;
use ratatui::widgets::{Block, BorderType, Row, Table, TableState};
use ratatui::{DefaultTerminal, Frame};
use std::borrow::Cow;
use std::ffi::OsStr;

pub struct App<'a> {
    pages: Vec<Page<'a>>,
    timezone: TimeZone,
}

impl<'a> App<'a> {
    pub fn run(scan: &'a ExpandedScan) -> Result<()> {
        let mut app = Self::new(scan);
        ratatui::run(|terminal| app.run_(terminal))
    }

    fn new(scan: &'a ExpandedScan) -> Self {
        let timezone = TimeZone::system();
        Self {
            pages: vec![Page::new(scan, &timezone)],
            timezone,
        }
    }

    fn run_(&mut self, terminal: &mut DefaultTerminal) -> Result<()> {
        loop {
            terminal.draw(|frame| self.pages.last_mut().unwrap().render(frame))?;
            if !self.handle_event()? {
                return Ok(());
            }
        }
    }

    fn handle_event(&mut self) -> Result<bool> {
        match event::read()? {
            Event::Key(key) if key.code == KeyCode::Esc => {
                return Ok(self.pop());
            }
            Event::Key(key) if key.code == KeyCode::Left => {
                self.pop();
            }
            Event::Key(key) => {
                if let Some(page) = self
                    .pages
                    .last_mut()
                    .unwrap()
                    .handle_event(key, &self.timezone)
                {
                    self.pages.push(page);
                }
            }
            _ => (),
        }
        Ok(true)
    }

    fn pop(&mut self) -> bool {
        if self.pages.len() == 1 {
            false
        } else {
            self.pages.pop();
            true
        }
    }
}

struct Page<'a> {
    scan: &'a ExpandedScan,
    rows: Vec<(&'a OsStr, Row<'a>)>,
    table_state: TableState,
}

impl<'a> Page<'a> {
    fn new(scan: &'a ExpandedScan, timezone: &TimeZone) -> Self {
        let rows = Self::rows(scan, timezone);
        let mut table_state = TableState::default();
        table_state.select_first();
        Self {
            scan,
            rows,
            table_state,
        }
    }

    fn rows<'scan>(
        scan: &'scan ExpandedScan,
        timezone: &TimeZone,
    ) -> Vec<(&'scan OsStr, Row<'scan>)> {
        let mut entries: Vec<_> = scan
            .map
            .keys()
            .map(|k| (k.as_os_str(), k.to_string_lossy()))
            .collect();
        entries.sort_unstable();

        entries
            .into_iter()
            .map(|(key, filename)| {
                let (size, total_files, mode, modified): (
                    Cow<'_, str>,
                    Cow<'_, str>,
                    Cow<'_, str>,
                    Cow<'_, str>,
                ) = scan
                    .map
                    .get(key)
                    .and_then(|entry| {
                        entry
                            .as_ref()
                            .map(|(metadata, summary, entry)| {
                                let is_directory = entry.as_ref().is_ok_and(|entry| {
                                    matches!(entry, ExpandedScanEntry::Directory(_))
                                });
                                let size = if is_directory {
                                    let total_size = format!("{:?}", Bytes(summary.total_bytes));
                                    format!("{total_size:>8}")
                                } else {
                                    let size = format!("{:?}", Bytes(metadata.len));
                                    format!("{size:>8}")
                                };
                                let total_files = if is_directory {
                                    format!("{:>8?}", summary.total_files).into()
                                } else {
                                    "".into()
                                };
                                let mode = format!("{:>6o}", metadata.mode);
                                let modified: Cow<'_, str> = metadata
                                    .modified
                                    .and_then(|t| {
                                        let t = Timestamp::try_from(t).ok()?;
                                        t.to_zoned_datetime(timezone.clone());
                                        Some(t.strftime("%F").to_string().into())
                                    })
                                    .unwrap_or("???".into());
                                (size.into(), total_files, mode.into(), modified)
                            })
                            .ok()
                    })
                    .unwrap_or(("???".into(), "???".into(), "???".into(), "???".into()));
                (key, Row::new([size, total_files, mode, modified, filename]))
            })
            .collect()
    }

    fn handle_event(&mut self, event: KeyEvent, timezone: &TimeZone) -> Option<Self> {
        if event.code == KeyCode::Home {
            self.table_state.select_first();
        } else if event.code == KeyCode::End {
            self.table_state.select_last();
        } else if event.code == KeyCode::Down {
            self.table_state.scroll_down_by(1);
        } else if event.code == KeyCode::PageDown {
            self.table_state.scroll_down_by(10);
        } else if event.code == KeyCode::Up {
            self.table_state.scroll_up_by(1);
        } else if event.code == KeyCode::PageUp {
            self.table_state.scroll_up_by(10);
        } else if event.code == KeyCode::Enter || event.code == KeyCode::Right {
            let selected = self.table_state.selected().unwrap_or(0);
            let filename = self.rows.get(selected)?.0;
            let entry = self
                .scan
                .map
                .get(filename)?
                .as_ref()
                .ok()?
                .2
                .as_ref()
                .ok()?;
            if let ExpandedScanEntry::Directory(scan) = entry {
                return Some(Self::new(scan, timezone));
            }
        }
        None
    }

    fn render(&mut self, frame: &mut Frame) {
        let table = Table::new(
            self.rows.iter().map(|(_, row)| row.clone()),
            [
                Constraint::Length(8),
                Constraint::Length(8),
                Constraint::Length(6),
                Constraint::Length(10),
                Constraint::Min(8),
            ],
        )
        .column_spacing(2)
        .header(
            Row::new(vec!["Size", "Files", "Mode", "Modified", "Filename"])
                .style(Style::new().bold()),
        )
        .block(
            Block::bordered()
                .border_type(BorderType::Rounded)
                .title("Filesystem scanner"),
        )
        .row_highlight_style(Style::new().reversed());
        frame.render_stateful_widget(table, frame.area(), &mut self.table_state);
    }
}
