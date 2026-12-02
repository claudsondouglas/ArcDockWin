//! Funções extras do dock (efeitos, atalhos, ferramentas, zonas de janela e pré-visualização).
//! Começam desligadas (exceto `DEFAULT_ON`, o comportamento de sempre). Cada opção é uma linha desta tabela: a janela de Configurações
//! monta as páginas a partir dela e grava em `settings.txt` (mesmo arquivo das outras opções).

use crate::config;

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

const fn t(key: &'static str, label: &'static str, sub: &'static str) -> Extra {
    Extra { key, label, sub, kind: Kind::Toggle, needs: "" }
}

const fn s(key: &'static str, label: &'static str, min: f32, max: f32, def: f32, unit: &'static str, needs: &'static str) -> Extra {
    Extra { key, label, sub: "", kind: Kind::Slider { min, max, def, unit }, needs }
}

pub const STYLES: &[&str] = &["Sistema", "Escuro", "Claro", "Mínimo"];

pub const EXTRAS: &[Extra] = &[
    // Efeitos
    Extra { key: "fx_style", label: "Estilo do fundo", sub: "", kind: Kind::Choice(STYLES), needs: "" },
    t("fx_glow", "Luz sob o app em foco", "Um brilho suave no indicador"),
    s("fx_glow_level", "Intensidade da luz", 10.0, 100.0, 40.0, "%", "fx_glow"),
    t("fx_dyncolor", "Cor dinâmica na borda", "Usa a cor do ícone do app em foco"),
    s("fx_dyncolor_level", "Intensidade da cor", 10.0, 100.0, 35.0, "%", "fx_dyncolor"),
    t("fx_islands", "Dock em ilhas", "Separa os grupos onde há separadores"),
    s("fx_islands_gap", "Espaço entre as ilhas", 4.0, 40.0, 12.0, "px", "fx_islands"),
    s("fx_dot_level", "Opacidade dos indicadores", 20.0, 100.0, 100.0, "%", ""),
    t("fx_progress", "Progresso nos ícones", "A barrinha de download, cópia ou exportação dos apps"),
    t("dock_fullscreen", "Não mostrar o dock em tela cheia", "Jogos, vídeos e F11: a borda de baixo não chama o dock"),
    t("preview_single", "Prévia também com uma janela só", "Como na barra do Windows; sem ela, só com duas ou mais"),
    t("preview_close", "Fechar janelas pela prévia", "Um X aparece na miniatura ao passar o mouse"),
    // Atalhos
    t("diag_log", "Registro de diagnóstico", "Anota no arcdockwin.log por que o dock não abriu ou travou"),
    t("pin_heal", "Corrigir atalhos quando um app atualiza", "Acha a versão nova na mesma pasta"),
    t("pin_drop", "Soltar arquivos no dock", "Sobre um app: abre com ele. Fora dos ícones: fixa"),
    t("pin_folder_stack", "Pastas fixadas abrem como pilha", "Mostra o conteúdo acima do ícone"),
    t("pin_profiles", "Separar perfis do mesmo app", "Ex.: dois perfis do Claude, cada um no seu ícone"),
    // Mouse
    t("cur_shake", "Sacudir o mouse aumenta o cursor", "Feche o Shake to Find Cursor antes, para não brigarem"),
    s("cur_shake_size", "Tamanho ao sacudir", 150.0, 500.0, 300.0, "%", "cur_shake"),
    s("cur_shake_sens", "Sensibilidade", 1.0, 10.0, 5.0, "", "cur_shake"),
    // Ferramentas
    t("tool_shelf", "Prateleira", "Guarda arquivos de passagem (só o caminho)"),
    s("shelf_limit", "Itens na prateleira", 5.0, 50.0, 20.0, "", "tool_shelf"),
    t("tool_clip", "Histórico da área de transferência", "Só texto, na memória; nada vai para o disco"),
    s("clip_limit", "Itens no histórico", 10.0, 100.0, 30.0, "", "tool_clip"),
    t("tool_picker", "Coletor de cores", "Clique na ferramenta e depois em qualquer ponto da tela"),
    Extra { key: "picker_format", label: "Formato copiado", sub: "", kind: Kind::Choice(&["HEX", "RGB"]), needs: "tool_picker" },
    t("tool_timer", "Pomodoro", "Foco e pausas em ciclos, com o tempo no ícone"),
    s("timer_min", "Foco", 5.0, 90.0, 25.0, "min", "tool_timer"),
    s("pomo_short", "Pausa curta", 1.0, 30.0, 5.0, "min", "tool_timer"),
    s("pomo_long", "Pausa longa", 5.0, 60.0, 15.0, "min", "tool_timer"),
    s("pomo_rounds", "Focos até a pausa longa", 2.0, 8.0, 4.0, "", "tool_timer"),
    Extra { key: "pomo_auto", label: "Começar a próxima fase sozinho", sub: "", kind: Kind::Toggle, needs: "tool_timer" },
    t("tool_music", "Música ao lado do dock", "Capa, controles e a barra da faixa num quadro à parte"),
    // Janelas
    t("zones_on", "Zona ao arrastar com Shift", "Desligue o FancyZones antes, para não brigarem"),
    s("zone_left", "Margem esquerda", 0.0, 300.0, 31.0, "px", "zones_on"),
    s("zone_top", "Margem de cima", 0.0, 300.0, 1.0, "px", "zones_on"),
    s("zone_right", "Margem direita", 0.0, 300.0, 25.0, "px", "zones_on"),
    s("zone_bottom", "Margem de baixo", 0.0, 300.0, 32.0, "px", "zones_on"),
    s("zone_flash", "Destaque da zona", 5.0, 60.0, 18.0, "%", "zones_on"),
    t("shadow_on", "Sombra extra na janela encaixada", "Desenhada pelo dock, atrás da janela"),
    s("shadow_level", "Intensidade da sombra", 5.0, 100.0, 35.0, "%", "shadow_on"),
    s("shadow_soft", "Suavidade da sombra", 4.0, 60.0, 22.0, "px", "shadow_on"),
    // Pré-visualização
    t("ql_on", "Pré-visualizar com Espaço", "No Explorador; pausa enquanto o Peek estiver aberto"),
    t("ql_ctrl", "Usar Ctrl+Espaço", "Em vez de só Espaço"),
    s("ql_size", "Tamanho da janela", 40.0, 95.0, 72.0, "%", "ql_on"),
    s("ql_text_kb", "Limite para texto", 64.0, 4096.0, 1024.0, "KB", "ql_on"),
    // Barra do topo: visual
    Extra { key: "bar_style", label: "Fundo da barra", sub: "", kind: Kind::Choice(BAR_STYLES), needs: "" },
    Extra { key: "bar_ink", label: "Cor do texto", sub: "", kind: Kind::Choice(&["Automática", "Clara", "Escura"]), needs: "" },
    t("bar_shadow", "Sombra leve no texto", "Ajuda a ler sobre wallpapers claros e escuros"),
    t("bar_dyncolor", "Cor dinâmica na linha de baixo", "Usa a cor do ícone do app em foco"),
    Extra { key: "bar_color", label: "Cor do fundo", sub: "", kind: Kind::Choice(BAR_COLORS), needs: "bar_style=3" },
    s("bar_opacity", "Opacidade do fundo", 0.0, 100.0, 85.0, "%", "bar_style=3"),
    Extra { key: "bar_blur", label: "Desfoque atrás da barra", sub: "", kind: Kind::Toggle, needs: "bar_style=3" },
    Extra { key: "bar_line", label: "Linha embaixo", sub: "", kind: Kind::Toggle, needs: "bar_style=3" },
    s("bar_radius", "Arredondar os cantos de baixo", 0.0, 16.0, 0.0, "px", "bar_style=3"),
    t("bar_app_menus", "Menus Arquivo e Editar", "Ao lado do nome do app em foco, como no macOS"),
    t("bar_autohide", "Ocultar a barra automaticamente", "Aparece quando o mouse encosta no topo da tela"),
    // Barra do topo: recursos
    t("bar_net", "Velocidade da rede no painel de desempenho", "Download e upload, no clique do CPU/RAM"),
    t("bar_dnd", "Não incomodar na Central de Controle", "Silencia os avisos do Windows"),
    t("bar_world", "Relógios mundiais no calendário", "Escolha as cidades no próprio calendário"),
    t("bar_focus_dnd", "Não incomodar durante o foco", "Desliga nas pausas e quando para"),
    s("bar_event_alert", "Aviso antes do compromisso", 0.0, 60.0, 10.0, "min", ""),
    t("bar_battery_time", "Tempo restante ao lado da bateria", "Só quando está na bateria"),
    Extra { key: "bar_temp_unit", label: "Temperatura", sub: "", kind: Kind::Choice(&["Celsius", "Fahrenheit"]), needs: "" },
];

pub const BAR_STYLES: &[&str] = &["Transparente", "Como o dock", "Preto", "Personalizado"];
/// Cores do fundo personalizado: pretos e cinzas, tons escuros sóbrios, branco e a cor de
/// destaque do Windows (a última).
pub const BAR_COLORS: &[&str] = &[
    "Preto puro",
    "Quase preto",
    "Grafite",
    "Cinza",
    "Azul-noite",
    "Verde-escuro",
    "Berinjela",
    "Vinho",
    "Areia",
    "Branco",
    "Destaque",
];

/// RGB da cor `i` de [`BAR_COLORS`].
pub fn bar_color_rgb(i: usize) -> [u8; 3] {
    match i {
        0 => [0, 0, 0],
        1 => [18, 18, 20],
        2 => [38, 40, 44],
        3 => [78, 80, 86],
        4 => [16, 26, 48],
        5 => [16, 44, 32],
        6 => [42, 26, 52],
        7 => [72, 18, 30],
        8 => [222, 212, 194],
        9 => [246, 246, 248],
        _ => {
            let c = crate::accent_color().unwrap_or([0, 95, 184, 255]);
            [c[0], c[1], c[2]]
        }
    }
}

/// Liga/desliga que começam ligados.
/// Só o que já era o comportamento antes das opções (esconder o dock em tela cheia).
const DEFAULT_ON: &[&str] = &["dock_fullscreen", "diag_log"];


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
        "fx" => {
            crate::progress::sync();
            crate::apply_settings(false);
        }
        "cur" => crate::shake::sync(),
        "tool" | "shelf" | "clip" | "picker" | "timer" | "pomo" => {
            crate::clipboard::sync();
            crate::tools::sync();
            crate::apply_settings(false);
            crate::musicbar::sync();
        }
        "zones" | "zone" | "shadow" => crate::zones::sync(),
        "ql" => crate::quicklook::sync(),
        "bar" => crate::topbar::settings_changed(),
        "pin" => {
            crate::reload_pins();
            crate::apply_settings(false);
        }
        _ => {}
    }
}
