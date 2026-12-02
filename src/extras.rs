//! Funções extras do dock (efeitos, atalhos, ferramentas, zonas de janela e pré-visualização).
//! Cada função nova entra aqui como uma linha da tabela `EXTRAS`.
//! Começam desligadas (exceto `DEFAULT_ON`, o comportamento de sempre). Cada opção é uma linha desta tabela: a janela de Configurações
//! monta as páginas a partir dela e grava em `settings.txt` (mesmo arquivo das outras opções).

use crate::config;

// `Toggle` e `Choice` só passam a ser usados quando as próximas funções entram (PRs seguintes).
#[allow(dead_code)]
#[derive(Clone, Copy)]
pub enum Kind {
    /// Liga/desliga (padrão desligado).
    Toggle,
    /// Controle deslizante em números inteiros: mínimo, máximo, padrão e unidade.
    Slider { min: f32, max: f32, def: f32, unit: &'static str },
    /// Escolha entre opções (segmentos); padrão = 0.
    Choice(&'static [&'static str]),
}

pub struct Extra {
    pub key: &'static str,
    pub label: &'static str,
    /// Explicação embaixo do texto (vazio = nenhuma).
    pub sub: &'static str,
    pub kind: Kind,
    /// Só vale (e só se mexe) com esta outra opção ligada; vazio = sempre.
    pub needs: &'static str,
}

#[allow(dead_code)]
const fn t(key: &'static str, label: &'static str, sub: &'static str) -> Extra {
    Extra { key, label, sub, kind: Kind::Toggle, needs: "" }
}

const fn s(key: &'static str, label: &'static str, min: f32, max: f32, def: f32, unit: &'static str, needs: &'static str) -> Extra {
    Extra { key, label, sub: "", kind: Kind::Slider { min, max, def, unit }, needs }
}

pub const EXTRAS: &[Extra] = &[
    s("fx_dot_level", "Opacidade dos indicadores", 20.0, 100.0, 100.0, "%", ""),
    t("dock_fullscreen", "Não mostrar o dock em tela cheia", "Jogos, vídeos e F11: a borda de baixo não chama o dock"),
    t("preview_single", "Prévia também com uma janela só", "Como na barra do Windows; sem ela, só com duas ou mais"),
    t("preview_close", "Fechar janelas pela prévia", "Um X aparece na miniatura ao passar o mouse"),
    t("zones_on", "Zona ao arrastar com Shift", "Desligue o FancyZones antes, para não brigarem"),
    s("zone_left", "Margem esquerda", 0.0, 300.0, 31.0, "px", "zones_on"),
    s("zone_top", "Margem de cima", 0.0, 300.0, 1.0, "px", "zones_on"),
    s("zone_right", "Margem direita", 0.0, 300.0, 25.0, "px", "zones_on"),
    s("zone_bottom", "Margem de baixo", 0.0, 300.0, 32.0, "px", "zones_on"),
    s("zone_flash", "Destaque da zona", 5.0, 60.0, 18.0, "%", "zones_on"),
    t("shadow_on", "Sombra extra na janela encaixada", "Desenhada pelo dock, atrás da janela"),
    s("shadow_level", "Intensidade da sombra", 5.0, 100.0, 35.0, "%", "shadow_on"),
    s("shadow_soft", "Suavidade da sombra", 4.0, 60.0, 22.0, "px", "shadow_on"),
];

/// Liga/desliga que começam ligados.
/// Só o que já era o comportamento antes das opções (esconder o dock em tela cheia); as demais começam desligadas.
const DEFAULT_ON: &[&str] = &["dock_fullscreen"];


pub fn index(key: &str) -> Option<usize> {
    EXTRAS.iter().position(|e| e.key == key)
}

/// Opção ligada (as que não são liga/desliga contam como ligadas).
pub fn on(key: &str) -> bool {
    match index(key).map(|i| EXTRAS[i].kind) {
        Some(Kind::Toggle) | None => match config::raw(key) {
            Some(v) => v == "1",
            None => DEFAULT_ON.contains(&key),
        },
        _ => true,
    }
}

/// Valor de um controle deslizante (ou da escolha, como número).
pub fn num(key: &str) -> f32 {
    match index(key).map(|i| EXTRAS[i].kind) {
        Some(Kind::Slider { min, max, def, .. }) => {
            config::raw(key).and_then(|v| v.parse().ok()).unwrap_or(def).clamp(min, max).round()
        }
        Some(Kind::Choice(opts)) => {
            config::raw(key).and_then(|v| v.parse::<usize>().ok()).filter(|&v| v < opts.len()).unwrap_or(0) as f32
        }
        _ => on(key) as u8 as f32,
    }
}

pub fn choice(key: &str) -> usize {
    num(key) as usize
}

/// Habilitada: a opção de que ela depende está ligada.
pub fn enabled(i: usize) -> bool {
    let n = EXTRAS[i].needs;
    match n.split_once('=') {
        Some((k, v)) => v.parse().is_ok_and(|v: usize| choice(k) == v),
        None => n.is_empty() || on(n),
    }
}

/// Fração (0..1) do controle deslizante `i`.
pub fn fraction(i: usize) -> f32 {
    match EXTRAS[i].kind {
        Kind::Slider { min, max, .. } => (num(EXTRAS[i].key) - min) / (max - min),
        _ => 0.0,
    }
}

pub fn step(i: usize) -> f32 {
    match EXTRAS[i].kind {
        Kind::Slider { min, max, .. } => 1.0 / (max - min),
        _ => 0.1,
    }
}

pub fn label(i: usize) -> String {
    match EXTRAS[i].kind {
        Kind::Slider { unit, .. } => {
            let v = num(EXTRAS[i].key);
            if unit.is_empty() { format!("{v}") } else if unit == "%" { format!("{v}%") } else { format!("{v} {unit}") }
        }
        _ => String::new(),
    }
}

/// Muda o controle deslizante `i` para a fração `v`; devolve se mudou.
pub fn slide(i: usize, v: f32) -> bool {
    let Kind::Slider { min, max, .. } = EXTRAS[i].kind else { return false };
    let x = (min + v.clamp(0.0, 1.0) * (max - min)).round();
    let key = EXTRAS[i].key;
    if x == num(key) {
        return false;
    }
    config::set_raw(key, x.to_string());
    changed(key);
    true
}

pub fn toggle(i: usize) {
    let key = EXTRAS[i].key;
    config::set_raw(key, if on(key) { "0".into() } else { "1".into() });
    changed(key);
}

pub fn set_choice(i: usize, c: usize) {
    let key = EXTRAS[i].key;
    config::set_raw(key, c.to_string());
    changed(key);
}

/// Aplica a mudança da opção `key` em quem depende dela.
pub fn changed(key: &str) {
    match key.split('_').next().unwrap_or("") {
        "fx" => crate::apply_settings(false),
        "zones" | "zone" | "shadow" => crate::zones::sync(),
        _ => {}
    }
}
