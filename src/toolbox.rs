//! Painel de Ferramentas da barra do topo: um ícone só na barra e, dentro, abas para o
//! Pomodoro, a área de transferência, as cores, notas rápidas, o conversor e a captura.
//! Cada aba reaproveita o painel que já existe (os ids dele valem lá dentro; as abas usam
//! ids a partir de 9000).

use std::cell::Cell;
use std::sync::Mutex;

use crate::extras;
use crate::i18n::tr;
use crate::panel::{self, CellStyle, Event, Item, PanelContent, Widget};

#[derive(Clone, Copy, PartialEq)]
pub enum Tab {
    Focus,
    Clip,
    Colors,
    Notes,
    Calc,
    Shot,
}

const TAB_ID: u32 = 9000;

thread_local! {
    /// Última aba usada (o painel abre nela de novo).
    static LAST: Cell<Option<Tab>> = const { Cell::new(None) };
}

/// Abas visíveis (as ferramentas desligadas nas Configurações somem).
fn tabs() -> Vec<(Tab, &'static str)> {
    let mut v = Vec::new();
    if extras::on("tool_timer") {
        v.push((Tab::Focus, "Foco"));
    }
    if extras::on("tool_clip") {
        v.push((Tab::Clip, "Copiados"));
    }
    if extras::on("tool_picker") {
        v.push((Tab::Colors, "Cores"));
    }
    v.push((Tab::Notes, "Notas"));
    v.push((Tab::Calc, "Conversor"));
    v.push((Tab::Shot, "Captura"));
    v
}

pub struct ToolsPanel {
    tab: Tab,
    inner: Box<dyn PanelContent>,
}

fn make(tab: Tab) -> Box<dyn PanelContent> {
    match tab {
        Tab::Focus => Box::new(crate::tools::TimerPanel),
        Tab::Clip => Box::new(crate::tools::ClipPanel),
        Tab::Colors => Box::new(crate::tools::Palette),
        Tab::Notes => Box::new(Notes { round_: 0 }),
        Tab::Calc => Box::new(Calc { input: String::new() }),
        Tab::Shot => Box::new(crate::topextra::ShotPanel),
    }
}

impl ToolsPanel {
    pub fn new() -> Self {
        let list = tabs();
        // Com o Pomodoro rodando ou esperando, abre nele.
        let busy = crate::tools::pomo_bar().is_some() || crate::tools::pomo_waiting().is_some();
        let tab = if busy && list.iter().any(|t| t.0 == Tab::Focus) {
            Tab::Focus
        } else {
            LAST.get().filter(|t| list.iter().any(|x| x.0 == *t)).unwrap_or(list[0].0)
        };
        Self { tab, inner: make(tab) }
    }
}

impl PanelContent for ToolsPanel {
    fn width(&self) -> f32 {
        390.0
    }
    fn build(&mut self) -> Vec<Widget> {
        let list = tabs();
        let cols = list.len().min(6);
        let cells = list
            .iter()
            .enumerate()
            .map(|(i, (t, name))| crate::panel::Cell {
                text: tr(name),
                style: if *t == self.tab { CellStyle::Tab } else { CellStyle::Normal },
                id: (*t != self.tab).then_some(TAB_ID + i as u32),
                marks: 0,
            })
            .collect();
        let mut out = vec![Widget::Grid { cols, cells }, Widget::Separator];
        out.extend(self.inner.build());
        out
    }
    fn event(&mut self, ev: Event) -> bool {
        if let Event::Click(id) = ev
            && id >= TAB_ID
            && let Some((t, _)) = tabs().get((id - TAB_ID) as usize)
        {
            self.tab = *t;
            LAST.set(Some(*t));
            self.inner = make(*t);
            return true;
        }
        self.inner.event(ev)
    }
    fn notify(&mut self, msg: u32, wp: usize) -> bool {
        self.inner.notify(msg, wp)
    }
}

// ---------------------------------------------------------------------------------------------
// Notas rápidas: uma por linha em notas.txt (o Bloco de Notas abre o arquivo para textos longos).

fn notes_file() -> std::path::PathBuf {
    crate::apps::config_path().with_file_name("notas.txt")
}

fn notes() -> Vec<String> {
    std::fs::read_to_string(notes_file())
        .unwrap_or_default()
        .lines()
        .filter(|l| !l.trim().is_empty())
        .map(String::from)
        .collect()
}

fn save_notes(list: &[String]) {
    let _ = std::fs::write(notes_file(), list.join("\r\n"));
}

/// Campo da nota nova: o id muda a cada nota guardada (campo novo = vazio de novo).
const N_NEW: u32 = 100;
const N_OPEN: u32 = 2;
const N_ROW: u32 = 1000;

struct Notes {
    round_: u32,
}

impl PanelContent for Notes {
    fn build(&mut self) -> Vec<Widget> {
        let list = notes();
        let mut out = vec![Widget::Field { id: N_NEW + self.round_ % 100, placeholder: tr("Nova nota (Enter para guardar)"), password: false }];
        if list.is_empty() {
            out.push(Widget::Text(tr("Anote algo rápido; fica guardado aqui.")));
        } else {
            let items = list
                .iter()
                .enumerate()
                .rev()
                .take(10)
                .map(|(i, t)| Item { id: N_ROW + i as u32, icon: None, glyph: 0xE70B, text: t.chars().take(80).collect(), hint: String::new() , button: None})
                .collect::<Vec<_>>();
            let rows = items.len();
            out.push(Widget::List { items, rows, selected: None, scroll: None, big: false });
            out.push(Widget::Text(tr("Clique para copiar; botão direito apaga.")));
        }
        out.push(Widget::Row { id: N_OPEN, glyph: Some(0xE8A5), text: tr("Abrir todas no Bloco de Notas"), sub: None, selected: false });
        out
    }
    fn event(&mut self, ev: Event) -> bool {
        match ev {
            Event::Submit(id, t) if (N_NEW..N_NEW + 100).contains(&id) && !t.trim().is_empty() => {
                let mut list = notes();
                list.push(t.trim().to_string());
                save_notes(&list);
                self.round_ += 1;
                true
            }
            Event::Click(id) if id >= N_ROW => {
                if let Some(t) = notes().get((id - N_ROW) as usize) {
                    crate::clipboard::set_text(t);
                }
                panel::close();
                false
            }
            Event::RightClick(id) if id >= N_ROW => {
                let mut list = notes();
                if ((id - N_ROW) as usize) < list.len() {
                    list.remove((id - N_ROW) as usize);
                    save_notes(&list);
                }
                true
            }
            Event::Click(N_OPEN) => {
                if !notes_file().exists() {
                    save_notes(&[]);
                }
                panel::close();
                crate::topextra::open(&notes_file().to_string_lossy());
                false
            }
            _ => false,
        }
    }
}

// ---------------------------------------------------------------------------------------------
// Conversor: contas, porcentagens, unidades e moedas, enquanto digita.

const C_FIELD: u32 = 1;
const C_COPY: u32 = 2;

struct Calc {
    input: String,
}

impl PanelContent for Calc {
    fn build(&mut self) -> Vec<Widget> {
        let mut out = vec![Widget::Field { id: C_FIELD, placeholder: tr("Ex.: 150 usd · 18% de 2400 · 5 km em mi"), password: false }];
        match crate::toolbox::convert(&self.input) {
            Some((result, detail)) => {
                out.push(Widget::Title(result));
                if !detail.is_empty() {
                    out.push(Widget::Text(detail));
                }
                out.push(Widget::Row { id: C_COPY, glyph: Some(0xE8C8), text: tr("Copiar o resultado"), sub: None, selected: false });
            }
            None if self.input.trim().is_empty() => {
                out.push(Widget::Text(tr(
                    "Contas (2400*0,18), porcentagem (15% de 80), medidas (3 h em min, 70 kg em lb, 30 c em f) e moedas (100 eur em brl).",
                )));
            }
            None => out.push(Widget::Text(tr("Não entendi. Tente “10 usd em brl” ou “(3+4)*2”."))),
        }
        out
    }
    fn event(&mut self, ev: Event) -> bool {
        match ev {
            Event::Text(C_FIELD, t) => {
                self.input = t.to_string();
                true
            }
            Event::Click(C_COPY) | Event::Submit(C_FIELD, _) => {
                if let Some((r, _)) = convert(&self.input) {
                    // Só o número (sem a unidade) cola melhor em planilha e formulário.
                    let n: String = r.chars().take_while(|c| c.is_ascii_digit() || matches!(c, ',' | '.' | '-' | ' ')).collect();
                    crate::clipboard::set_text(n.trim());
                }
                panel::close();
                false
            }
            _ => false,
        }
    }
}

/// Número no jeito brasileiro: 1.234,56 (até 6 casas, sem zeros sobrando).
pub fn fmt_num(v: f64) -> String {
    if !v.is_finite() {
        return "—".into();
    }
    let decimals = if v.abs() >= 1000.0 { 2 } else if v.abs() >= 1.0 { 4 } else { 6 };
    let s = format!("{:.*}", decimals, v);
    let (int, frac) = s.split_once('.').unwrap_or((&s, ""));
    let frac = frac.trim_end_matches('0');
    let neg = int.starts_with('-');
    let digits: Vec<char> = int.trim_start_matches('-').chars().collect();
    let mut grouped = String::new();
    for (i, c) in digits.iter().enumerate() {
        if i > 0 && (digits.len() - i) % 3 == 0 {
            grouped.push('.');
        }
        grouped.push(*c);
    }
    format!("{}{}{}", if neg { "-" } else { "" }, grouped, if frac.is_empty() { String::new() } else { format!(",{frac}") })
}

/// Normaliza números escritos com vírgula decimal e ponto de milhar ("2.400,50" → "2400.50",
/// "2,5" → "2.5", "2.400" → "2400"; "1.5" continua 1.5).
fn normalize(s: &str) -> String {
    let s = s.trim().to_lowercase().replace('×', "*").replace('÷', "/");
    let chars: Vec<char> = s.chars().collect();
    let has_comma = chars.windows(3).any(|w| w[0].is_ascii_digit() && w[1] == ',' && w[2].is_ascii_digit());
    let mut out = String::new();
    for (i, &c) in chars.iter().enumerate() {
        let prev_digit = i > 0 && chars[i - 1].is_ascii_digit();
        let after = chars[i + 1..].iter().take_while(|c| c.is_ascii_digit()).count();
        match c {
            ',' if prev_digit && after > 0 => out.push('.'),
            // Ponto de milhar: com vírgula decimal no número, ou seguido de exatamente 3 dígitos.
            '.' if prev_digit && after == 3 && (has_comma || chars.get(i + 4).is_none_or(|n| !n.is_ascii_digit())) => {}
            _ => out.push(c),
        }
    }
    out
}

/// Conta com + - * / ^, parênteses e "x" como vezes.
fn eval(expr: &str) -> Option<f64> {
    struct P<'a> {
        s: &'a [u8],
        i: usize,
    }
    impl P<'_> {
        fn ws(&mut self) {
            while self.i < self.s.len() && self.s[self.i] == b' ' {
                self.i += 1;
            }
        }
        fn peek(&mut self) -> Option<u8> {
            self.ws();
            self.s.get(self.i).copied()
        }
        fn expr(&mut self) -> Option<f64> {
            let mut v = self.term()?;
            while let Some(c @ (b'+' | b'-')) = self.peek() {
                self.i += 1;
                let r = self.term()?;
                v = if c == b'+' { v + r } else { v - r };
            }
            Some(v)
        }
        fn term(&mut self) -> Option<f64> {
            let mut v = self.pow()?;
            while let Some(c @ (b'*' | b'/' | b'x')) = self.peek() {
                self.i += 1;
                let r = self.pow()?;
                v = if c == b'/' { v / r } else { v * r };
            }
            Some(v)
        }
        fn pow(&mut self) -> Option<f64> {
            let b = self.unary()?;
            if self.peek() == Some(b'^') {
                self.i += 1;
                return Some(b.powf(self.pow()?));
            }
            Some(b)
        }
        fn unary(&mut self) -> Option<f64> {
            match self.peek()? {
                b'-' => {
                    self.i += 1;
                    Some(-self.unary()?)
                }
                b'+' => {
                    self.i += 1;
                    self.unary()
                }
                b'(' => {
                    self.i += 1;
                    let v = self.expr()?;
                    (self.peek()? == b')').then(|| self.i += 1)?;
                    Some(v)
                }
                _ => {
                    let start = self.i;
                    while self.i < self.s.len() && (self.s[self.i].is_ascii_digit() || self.s[self.i] == b'.') {
                        self.i += 1;
                    }
                    let mut v: f64 = std::str::from_utf8(&self.s[start..self.i]).ok()?.parse().ok()?;
                    if self.peek() == Some(b'%') {
                        self.i += 1;
                        v /= 100.0;
                    }
                    Some(v)
                }
            }
        }
    }
    let mut p = P { s: expr.as_bytes(), i: 0 };
    let v = p.expr()?;
    (p.peek().is_none()).then_some(v)
}

/// Unidades: (nomes, grandeza, fator para a base). Temperatura é à parte.
const UNITS: &[(&[&str], &str, f64)] = &[
    (&["km", "quilometro", "quilometros", "quilômetro", "quilômetros"], "len", 1000.0),
    (&["m", "metro", "metros"], "len", 1.0),
    (&["cm", "centimetro", "centimetros", "centímetros"], "len", 0.01),
    (&["mm", "milimetro", "milímetros"], "len", 0.001),
    (&["mi", "milha", "milhas", "mile", "miles"], "len", 1609.344),
    (&["ft", "pe", "pés", "pes", "feet", "foot"], "len", 0.3048),
    (&["in", "pol", "polegada", "polegadas", "inch"], "len", 0.0254),
    (&["kg", "quilo", "quilos"], "mass", 1000.0),
    (&["g", "grama", "gramas"], "mass", 1.0),
    (&["mg"], "mass", 0.001),
    (&["lb", "lbs", "libra-peso"], "mass", 453.59237),
    (&["oz", "onça", "oncas"], "mass", 28.349523),
    (&["l", "litro", "litros"], "vol", 1.0),
    (&["ml"], "vol", 0.001),
    (&["gal", "galao", "galão"], "vol", 3.785411784),
    (&["s", "seg", "segundo", "segundos"], "time", 1.0),
    (&["min", "minuto", "minutos"], "time", 60.0),
    (&["h", "hora", "horas"], "time", 3600.0),
    (&["dia", "dias", "d"], "time", 86400.0),
    (&["semana", "semanas"], "time", 604800.0),
    (&["b", "byte", "bytes"], "data", 1.0),
    (&["kb"], "data", 1024.0),
    (&["mb"], "data", 1048576.0),
    (&["gb"], "data", 1073741824.0),
    (&["tb"], "data", 1099511627776.0),
    (&["km/h", "kmh"], "speed", 1.0 / 3.6),
    (&["m/s"], "speed", 1.0),
    (&["mph"], "speed", 0.44704),
];

/// Saída padrão quando não se diz "em ...".
fn default_target(unit: &str) -> Option<&'static str> {
    Some(match unit {
        "km" => "mi",
        "mi" => "km",
        "m" => "ft",
        "ft" => "m",
        "cm" => "in",
        "in" => "cm",
        "kg" => "lb",
        "lb" => "kg",
        "g" => "oz",
        "oz" => "g",
        "l" => "gal",
        "gal" => "l",
        "h" => "min",
        "min" => "h",
        "dia" => "h",
        "gb" => "mb",
        "mb" => "gb",
        "km/h" => "mph",
        "mph" => "km/h",
        _ => return None,
    })
}

fn unit(name: &str) -> Option<(&'static str, &'static str, f64)> {
    UNITS.iter().find(|u| u.0.contains(&name)).map(|u| (u.0[0], u.1, u.2))
}

fn temp(name: &str) -> Option<&'static str> {
    Some(match name {
        "c" | "°c" | "celsius" | "ºc" => "°C",
        "f" | "°f" | "fahrenheit" | "ºf" => "°F",
        "k" | "kelvin" => "K",
        _ => return None,
    })
}

fn currency(name: &str) -> Option<&'static str> {
    Some(match name {
        "usd" | "us$" | "$" | "dolar" | "dólar" | "dolares" | "dólares" => "USD",
        "brl" | "r$" | "real" | "reais" => "BRL",
        "eur" | "€" | "euro" | "euros" => "EUR",
        "gbp" | "£" | "libra" | "libras" => "GBP",
        "jpy" | "iene" | "ienes" => "JPY",
        "ars" | "peso" | "pesos" => "ARS",
        "cad" => "CAD",
        "aud" => "AUD",
        "chf" => "CHF",
        "cny" | "yuan" => "CNY",
        "mxn" => "MXN",
        "clp" => "CLP",
        _ => return None,
    })
}

/// Cotações (base USD), lidas uma vez por dia de open.er-api.com (sem conta).
static RATES: Mutex<Option<(u64, Vec<(String, f64)>)>> = Mutex::new(None);
static RATES_BUSY: Mutex<bool> = Mutex::new(false);

fn rates_file() -> std::path::PathBuf {
    crate::apps::config_path().with_file_name("cotacoes.txt")
}

fn now_secs() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

fn rate(code: &str) -> Option<f64> {
    let mut slot = RATES.lock().ok()?;
    if slot.is_none() {
        // Do arquivo: "hora\nCOD=valor\n...".
        let text = std::fs::read_to_string(rates_file()).unwrap_or_default();
        let mut lines = text.lines();
        if let Some(at) = lines.next().and_then(|l| l.parse().ok()) {
            let list = lines.filter_map(|l| l.split_once('=')).filter_map(|(k, v)| Some((k.to_string(), v.parse().ok()?))).collect();
            *slot = Some((at, list));
        }
    }
    let stale = slot.as_ref().is_none_or(|(at, _)| now_secs().saturating_sub(*at) > 86_400);
    let found = slot.as_ref().and_then(|(_, l)| l.iter().find(|(k, _)| k == code).map(|x| x.1));
    drop(slot);
    if stale {
        fetch_rates();
    }
    found
}

fn fetch_rates() {
    {
        let Ok(mut b) = RATES_BUSY.lock() else { return };
        if *b {
            return;
        }
        *b = true;
    }
    std::thread::spawn(|| {
        let host = windows::core::HSTRING::from("open.er-api.com");
        let path = windows::core::HSTRING::from("/v6/latest/USD");
        if let Some((200, body)) = crate::usage::http_get(windows::core::PCWSTR(host.as_ptr()), windows::core::PCWSTR(path.as_ptr()), "") {
            let j = String::from_utf8_lossy(&body);
            if let Some(i) = j.find("\"rates\":{") {
                let rest = &j[i + 9..];
                let end = rest.find('}').unwrap_or(rest.len());
                let list: Vec<(String, f64)> = rest[..end]
                    .split(',')
                    .filter_map(|p| {
                        let (k, v) = p.split_once(':')?;
                        Some((k.trim().trim_matches('"').to_string(), v.trim().parse().ok()?))
                    })
                    .collect();
                let at = now_secs();
                let text: String = std::iter::once(at.to_string()).chain(list.iter().map(|(k, v)| format!("{k}={v}"))).collect::<Vec<_>>().join("\n");
                let _ = std::fs::write(rates_file(), text);
                if let Ok(mut s) = RATES.lock() {
                    *s = Some((at, list));
                }
            }
        }
        if let Ok(mut b) = RATES_BUSY.lock() {
            *b = false;
        }
    });
}

/// Resultado e uma linha de explicação. None = não é conta nem conversão.
pub fn convert(input: &str) -> Option<(String, String)> {
    let s = normalize(input);
    if s.is_empty() {
        return None;
    }
    // "x% de y" / "x% of y"
    for sep in ["% de ", "% do ", "% da ", "% of "] {
        if let Some((a, b)) = s.split_once(sep) {
            let (p, base) = (eval(a)?, eval(b)?);
            return Some((fmt_num(p / 100.0 * base), format!("{}% {} {}", fmt_num(p), tr("de"), fmt_num(base))));
        }
    }
    // "<número> <unidade> [em|para|to|in] <unidade>"
    let (left, target) = match [" em ", " para ", " to ", " in ", " -> "].iter().find_map(|k| s.split_once(k)) {
        Some((l, t)) => (l.trim().to_string(), Some(t.trim().to_string())),
        None => (s.clone(), None),
    };
    let split = left.char_indices().find(|(_, c)| !(c.is_ascii_digit() || matches!(c, '.' | ' ' | '+' | '-' | '*' | '/' | '(' | ')' | '^')));
    let units = || -> Option<(String, String)> {
        let (i, _) = split?;
        let (num, name) = (left[..i].trim(), left[i..].trim());
        // "R$ 100" / "$ 50": símbolo antes do número.
        let (num, name) = if num.is_empty() {
            let j = name.find(|c: char| c.is_ascii_digit()).unwrap_or(name.len());
            (name[j..].trim(), name[..j].trim())
        } else {
            (num, name)
        };
        let v = eval(num)?;
        if let Some(from) = currency(name) {
            let to = match &target {
                Some(t) => currency(t)?,
                None if from == "BRL" => "USD",
                None => "BRL",
            };
            let (rf, rt) = (rate(from), rate(to));
            return match (rf, rt) {
                (Some(rf), Some(rt)) => {
                    let out = v / rf * rt;
                    Some((format!("{} {to}", fmt_num(out)), format!("{} {from} · 1 {from} = {} {to}", fmt_num(v), fmt_num(rt / rf))))
                }
                _ => Some((tr("Buscando a cotação…"), String::new())),
            };
        }
        if let Some(from) = temp(name) {
            let to = match &target {
                Some(t) => temp(t)?,
                None if from == "°C" => "°F",
                None => "°C",
            };
            let c = match from {
                "°C" => v,
                "°F" => (v - 32.0) * 5.0 / 9.0,
                _ => v - 273.15,
            };
            let out = match to {
                "°C" => c,
                "°F" => c * 9.0 / 5.0 + 32.0,
                _ => c + 273.15,
            };
            return Some((format!("{} {to}", fmt_num(out)), format!("{} {from}", fmt_num(v))));
        }
        let (fname, kind, f) = unit(name)?;
        let tname = match &target {
            Some(t) => t.as_str(),
            None => default_target(fname)?,
        };
        let (tname, tkind, tf) = unit(tname)?;
        if tkind != kind {
            return None;
        }
        let out = v * f / tf;
        Some((format!("{} {tname}", fmt_num(out)), format!("{} {fname}", fmt_num(v))))
    };
    if let Some(r) = units() {
        return Some(r);
    }
    let v = eval(&left)?;
    Some((fmt_num(v), String::new()))
}
