//! Painel de calendário (clique na hora da topbar): data por extenso e o mês em grade.

use windows::Win32::System::SystemInformation::GetLocalTime;

use crate::panel::{Cell, CellStyle, Event, PanelContent, Widget, glyph};

const DAYS: [&str; 7] = ["domingo", "segunda-feira", "terça-feira", "quarta-feira", "quinta-feira", "sexta-feira", "sábado"];
const DAYS_EN: [&str; 7] = ["Sunday", "Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday"];
const SHORT_EN: [&str; 7] = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"];
const MONTHS_EN: [&str; 12] = [
    "January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December",
];
const SHORT: [&str; 7] = ["dom", "seg", "ter", "qua", "qui", "sex", "sáb"];
const MONTHS: [&str; 12] = [
    "janeiro", "fevereiro", "março", "abril", "maio", "junho", "julho", "agosto", "setembro", "outubro",
    "novembro", "dezembro",
];
const PREV: u32 = 1;
const NEXT: u32 = 2;
/// Relógios mundiais: escolher cidades, pronto, e cada cidade (CITY + índice).
const PICK: u32 = 3;
const DONE: u32 = 4;
const CITY: u32 = 100;
const AG_LINK: u32 = 5;
const AG_REFRESH: u32 = 6;
/// Volta da lista de um dia para os próximos compromissos.
const DAY_CLEAR: u32 = 7;
/// Dia clicado no mês (DAY + dia).
const DAY: u32 = 200;

/// Dia da semana (0 = domingo), algoritmo de Sakamoto.
fn weekday(y: i32, m: u32, d: u32) -> usize {
    const T: [i32; 12] = [0, 3, 2, 5, 0, 3, 5, 1, 4, 6, 2, 4];
    let y = if m < 3 { y - 1 } else { y };
    (y + y / 4 - y / 100 + y / 400 + T[m as usize - 1] + d as i32).rem_euclid(7) as usize
}

fn days_in(y: i32, m: u32) -> u32 {
    match m {
        2 if (y % 4 == 0 && y % 100 != 0) || y % 400 == 0 => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    }
}

/// Mês mostrado (o de hoje ao abrir).
pub struct Calendar {
    year: i32,
    month: u32,
    /// Escolhendo as cidades dos relógios mundiais.
    picking: bool,
    /// Agenda (link iCal) embutida embaixo do mês.
    agenda: crate::topextra::AgendaPanel,
    /// Dia escolhido no mês mostrado (a lista mostra os compromissos dele).
    sel: Option<u32>,
}

impl Calendar {
    pub fn new() -> Self {
        let t = unsafe { GetLocalTime() };
        let mut agenda = crate::topextra::AgendaPanel::new();
        // Sem link: mostra só o convite para conectar (o campo abre no clique).
        agenda.editing = false;
        Self { year: t.wYear as i32, month: t.wMonth as u32, picking: false, agenda, sel: None }
    }
}

impl PanelContent for Calendar {
    fn width(&self) -> f32 {
        300.0
    }
    fn centered(&self) -> bool {
        true
    }

    fn build(&mut self) -> Vec<Widget> {
        if self.picking {
            let chosen = crate::topextra::chosen_cities();
            let mut out = vec![Widget::Heading { text: crate::i18n::tr("Relógios mundiais"), buttons: vec![(glyph::CHECK, DONE)] }];
            for (i, (name, _)) in crate::topextra::CITIES.iter().enumerate() {
                out.push(Widget::Row { id: CITY + i as u32, glyph: None, text: (*name).into(), sub: None, selected: chosen.contains(&i) });
            }
            return out;
        }
        if self.agenda.editing {
            return self.agenda.edit_widgets();
        }
        let mut out = self.month_view();
        // Agenda: próximos compromissos ou o convite para conectar.
        out.push(Widget::Separator);
        if crate::topextra::has_ical() {
            if let Some(d) = self.sel {
                let (y, m) = (self.year, self.month);
                let wd = weekday(y, m, d);
                let text = if crate::i18n::is_english() {
                    format!("{}, {} {}", DAYS_EN[wd], MONTHS_EN[m as usize - 1], d)
                } else {
                    format!("{}, {d} de {}", DAYS[wd], MONTHS[m as usize - 1])
                };
                out.push(Widget::Heading { text, buttons: vec![(0xE711, DAY_CLEAR)] });
                out.extend(self.agenda.day_widgets(y, m, d));
            } else {
                out.push(Widget::Heading { text: crate::i18n::tr("Agenda"), buttons: vec![(glyph::REFRESH, AG_REFRESH), (0xE71B, AG_LINK)] });
                out.extend(self.agenda.list_widgets(5));
            }
        } else {
            out.push(Widget::Row {
                id: AG_LINK,
                glyph: Some(0xE787),
                text: crate::i18n::tr("Conectar agenda (iCal)"),
                sub: Some(crate::i18n::tr("Google Agenda, Outlook ou iCloud")),
                selected: false,
            });
        }
        if crate::extras::on("bar_world") {
            out.push(Widget::Separator);
            out.push(Widget::Heading { text: crate::i18n::tr("Relógios mundiais"), buttons: vec![(0xE710, PICK)] });
            let rows = crate::topextra::world_rows(CITY);
            if rows.is_empty() {
                out.push(Widget::Text(crate::i18n::tr("Toque no + para escolher as cidades")));
            }
            out.extend(rows);
        }
        out
    }

    fn event(&mut self, ev: Event) -> bool {
        match ev {
            Event::Click(PICK) => {
                self.picking = true;
                true
            }
            Event::Click(DONE) => {
                self.picking = false;
                true
            }
            Event::Click(AG_LINK) => {
                self.agenda.editing = true;
                true
            }
            Event::Click(DAY_CLEAR) => {
                self.sel = None;
                true
            }
            Event::Click(id) if (DAY + 1..=DAY + 31).contains(&id) => {
                let d = id - DAY;
                self.sel = if self.sel == Some(d) { None } else { Some(d) };
                true
            }
            Event::Click(AG_REFRESH) => {
                crate::topextra::refresh_events();
                false
            }
            Event::Click(id) | Event::Submit(id, _) | Event::Text(id, _) | Event::Toggle(id, _) if crate::topextra::is_agenda_id(id) => self.agenda.event(ev),
            Event::Click(id) if self.picking && id >= CITY => {
                crate::topextra::toggle_city((id - CITY) as usize);
                true
            }
            ev => self.month_event(ev),
        }
    }

    /// Agenda lida de novo (link novo ou atualização): refaz a lista.
    fn notify(&mut self, msg: u32, wp: usize) -> bool {
        msg == crate::topextra::WM_EXTRA && wp == 2
    }
}

impl Calendar {
    fn month_view(&mut self) -> Vec<Widget> {
        let t = unsafe { GetLocalTime() };
        let (ty, tm, td) = (t.wYear as i32, t.wMonth as u32, t.wDay as u32);
        let title = if crate::i18n::is_traditional_chinese() {
            const DAYS_ZH: [&str; 7] = ["星期日", "星期一", "星期二", "星期三", "星期四", "星期五", "星期六"];
            format!("{ty}年{tm}月{td}日 {}", DAYS_ZH[weekday(ty, tm, td)])
        } else if crate::i18n::is_english() {
            format!("{}, {} {}, {}", DAYS_EN[weekday(ty, tm, td)], MONTHS_EN[tm as usize - 1], td, ty)
        } else {
            format!(
                "{}, {} de {} de {}",
                DAYS[weekday(ty, tm, td)],
                td,
                MONTHS[tm as usize - 1],
                ty
            )
        };

        let (y, m) = (self.year, self.month);
        let mut cells: Vec<Cell> = if crate::i18n::is_traditional_chinese() {
            ["日", "一", "二", "三", "四", "五", "六"]
                .iter()
                .map(|d| Cell { text: (*d).into(), style: CellStyle::Header, id: None, marks: 0 })
                .collect()
        } else if crate::i18n::is_english() {
            SHORT_EN.iter().map(|d| Cell { text: (*d).into(), style: CellStyle::Header, id: None, marks: 0 }).collect()
        } else {
            SHORT.iter().map(|d| Cell { text: (*d).into(), style: CellStyle::Header, id: None, marks: 0 }).collect()
        };
        // Sempre 6 semanas (a altura não muda ao trocar de mês), com os dias vizinhos apagados.
        let first = weekday(y, m, 1) as u32;
        let (py, pm) = if m == 1 { (y - 1, 12) } else { (y, m - 1) };
        let prev_days = days_in(py, pm);
        let days = days_in(y, m);
        // Com agenda: pontinho nos dias com compromisso (um por agenda) e o dia clicável.
        let agenda = crate::topextra::has_ical();
        let marks = if agenda { crate::topextra::day_marks(y, m) } else { Vec::new() };
        for i in 0..42u32 {
            if i < first || i - first >= days {
                let n = if i < first { prev_days - first + i + 1 } else { i - first - days + 1 };
                cells.push(Cell { text: n.to_string(), style: CellStyle::Dim, id: None, marks: 0 });
                continue;
            }
            let d = i - first + 1;
            let today = y == ty && m == tm && d == td;
            let style = if today {
                CellStyle::Accent
            } else if self.sel == Some(d) {
                CellStyle::Selected
            } else {
                CellStyle::Normal
            };
            let mk = marks.iter().find(|x| x.0 == d).map_or(0, |x| x.1);
            cells.push(Cell { text: d.to_string(), style, id: agenda.then_some(DAY + d), marks: mk });
        }

        let month_title = if crate::i18n::is_traditional_chinese() {
            format!("{y}年{m}月")
        } else if crate::i18n::is_english() {
            format!("{} {}", MONTHS_EN[m as usize - 1], y)
        } else {
            format!("{} de {}", MONTHS[m as usize - 1], y)
        };
        vec![
            Widget::Title(title),
            Widget::Heading {
                text: month_title,
                buttons: vec![(glyph::CHEVRON_LEFT, PREV), (glyph::CHEVRON_RIGHT, NEXT)],
            },
            Widget::Grid { cols: 7, cells },
        ]
    }

    fn month_event(&mut self, ev: Event) -> bool {
        match ev {
            Event::Click(PREV) => {
                self.sel = None;
                (self.year, self.month) = if self.month == 1 { (self.year - 1, 12) } else { (self.year, self.month - 1) };
                true
            }
            Event::Click(NEXT) => {
                self.sel = None;
                (self.year, self.month) = if self.month == 12 { (self.year + 1, 1) } else { (self.year, self.month + 1) };
                true
            }
            _ => false,
        }
    }
}
