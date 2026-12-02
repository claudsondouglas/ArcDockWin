# Novas funções (opcionais)

Este documento descreve tudo o que esta contribuição acrescenta ao ArcDockWin, onde cada coisa fica nos menus, como ligar e desligar, e **o que substitui ou reorganiza partes que já existiam** — para que cada mudança possa ser aceita ou recusada separadamente.

> **Transparência:** o código foi desenvolvido com ajuda de IA (Claude Code), com revisão e testes manuais no Windows por quem enviou o PR.

## Princípios

- **Tudo é opcional e tem chave de ligar/desligar.** Só `dock_fullscreen` (esconder o dock em tela cheia) vem ligado, por ser o comportamento de sempre. Todo o resto nasce desligado e só custa memória/CPU depois de ligado.
- **Nada novo roda em segundo plano sem a opção ligada** (clipboard, mouse, rede, clima, agenda etc.).
- **Sem novas dependências pesadas**; o desenho dos painéis usa o mesmo motor (tiny-skia + DirectWrite) do restante do app.
- **Idiomas:** todos os textos novos têm tradução em `locales/en.tsv` e `locales/zh-TW.tsv`; os demais idiomas caem no inglês.
- As opções ficam em `config.txt` como `chave=valor`. Cada linha da tabela `EXTRAS` em `src/extras.rs` vira uma linha em Configurações, então **adicionar uma opção nova é uma linha**.

## Organização do menu de Configurações

| Página | Conteúdo |
|---|---|
| **Dock** | Tamanho dos ícones, ampliação, ocultar, Downloads/Lixeira, prévia das janelas, vários monitores · *Aparência* (cantos, opacidade, espaços, margem, modo barra de tarefas) · *Efeitos* (estilo do fundo, luz, cor dinâmica, ilhas, progresso nos ícones, prévia com X, tela cheia) · *Ícones fixados* (corrigir atalhos, soltar arquivos, pilhas de pasta, perfis) |
| **Barra do topo** | Liga/desliga a barra · *Visual* (fundo, cor, opacidade, desfoque, linha, cantos, cor do texto, sombra, cor dinâmica, menus Arquivo/Editar, ocultar) · *Itens da barra* (módulos, zonas e ordem) · *Relógio e calendário* · *Recursos* (rede, Não incomodar, tempo da bateria, unidade de temperatura) |
| **Janelas** | Animação ao minimizar · *Encaixe nas zonas* (Shift ao arrastar) · *Sombra* |
| **Ferramentas** | Prateleira, histórico da área de transferência, coletor de cores · *Pomodoro* · *Música* |
| **Mouse e teclado** | Tecla Windows abre o lançador · *Pré-visualização com Espaço* · *Achar o cursor* (sacudir o mouse) |
| **Geral** | Iniciar com o Windows, atualizações, importar fixados, sobre |

Antes eram cinco páginas (Dock, Aparência, Animações, Barra do topo, Geral). *Aparência* e *Animações* viraram seções dentro de **Dock** e **Janelas** para abrir espaço às novas páginas sem deixar a lista de opções comprida demais.

Opções que dependem de outra aparecem esmaecidas até a "mãe" ser ligada (ex.: "Intensidade da luz" só com "Luz sob o app em foco").

## Módulos da barra do topo

Em **Barra do topo → Itens da barra** cada módulo tem interruptor, zona (esquerda/centro/direita) e setas para mudar a ordem. A pré-visualização acima da lista mostra o resultado.

| Módulo | O que faz | Padrão |
|---|---|---|
| Menu do sistema | Logo do Windows à esquerda: Sobre este PC, recentes, forçar encerramento, energia | ligado |
| Nome do app | App em foco em negrito; clique abre o menu dele | desligado |
| Área de trabalho virtual | Nome da área atual; clique/roda troca | desligado |
| Estatísticas, Relógio, Bandeja, Central, Mostrar área de trabalho, Teclado | Já existentes | ligados |
| Bateria | Nível, tempo restante e modo de energia (só aparece em notebook) | ligado |
| Volume | Clique abre o som, roda muda, botão do meio silencia | desligado |
| Brilho | Dentro da Central: monitor externo (DDC/CI) e notebook (WMI) | com a Central |
| Periféricos | Bateria de mouse, fones e teclado Bluetooth | desligado |
| Ferramentas | Histórico da área de transferência, coletor de cores, Pomodoro, prateleira | desligado |
| Captura de tela | Atalho para a Ferramenta de Captura | desligado |
| Clima | Open-Meteo, sem conta | desligado |
| Próximo compromisso / agendas | Um ou mais links iCal; pontinhos nos dias do calendário e lista ao clicar no dia | desligado |
| Notificações | Central (Win+N) com contagem | desligado |
| Claude / Codex | Uso do plano | desligados (já eram) |

## Recursos, um a um

### Dock → Efeitos
- **Estilo do fundo**: Sistema, Escuro, Claro ou Mínimo (só ícones).
- **Luz sob o app em foco**, **Cor dinâmica na borda**, **Dock em ilhas** (um vidro por grupo entre separadores), **Opacidade dos indicadores**, **Progresso nos ícones** (download/cópia dos apps).
- **Prévia também com uma janela só** e **Fechar janelas pela prévia** (X na miniatura). Sem eles o comportamento é o de antes (prévia só com 2+ janelas, sem X).
- **Não mostrar o dock em tela cheia** (ligado por padrão).

### Dock → Ícones fixados
Corrigir atalhos quando o app atualiza, soltar arquivos no dock (abre com o app / guarda na prateleira / fixa), pastas fixadas como pilha, perfis separados do mesmo app (`--user-data-dir`), grupos e modos de trabalho, nome e parâmetros por ícone (menu de contexto → Editar).

### Barra do topo
- **Fundo**: Sistema, Escuro, Claro ou Personalizado (cor, opacidade, desfoque, linha, cantos); cor do texto; sombra leve; cor dinâmica; **ocultar automaticamente**; **menus Arquivo e Editar** do app em foco.
- **Relógio**: 24 h, segundos, data, relógios mundiais, **aviso antes do compromisso**.
- **Agendas**: botão na janela do calendário. Aceita vários links iCal (use o "endereço secreto no formato iCal" do Google Agenda), cada agenda liga/desliga, mostrar todas juntas ou uma por vez; pontinhos coloridos por agenda no mês e lista do dia ao clicar.
- **Rede** (velocidade no painel CPU/RAM), **Não incomodar** na Central, **tempo restante da bateria**, unidade de temperatura.

### Janelas
- **Animação ao minimizar** com a cópia ao vivo do DWM (efeitos Gênio e Escala), mais leve que a foto antiga.
- **Encaixe nas zonas**: segure Shift ao arrastar uma janela. Margens e destaque ajustáveis. Desligue o FancyZones antes.
- **Sombra extra** na janela encaixada.

### Ferramentas
Prateleira (só o caminho dos arquivos), histórico da área de transferência (somente texto, só na memória), coletor de cores (formato configurável), Pomodoro (foco, pausas curta/longa, rodadas, "Não incomodar" durante o foco), Música (capa, controles e barra de progresso ao lado do dock).

### Mouse e teclado
Tecla Windows abre o lançador, **pré-visualização com Espaço** no Explorador (limite de texto e tamanho da janela configuráveis) e **sacudir o mouse aumenta o cursor**.

### Painéis (melhorias gerais)
Colar texto nos campos (Ctrl+V, Shift+Insert ou clique direito), cor de destaque lida da paleta de acento do Windows (em vez de preto em alguns PCs), texto sobre o destaque com contraste automático.

## Onde isto conflita com o que já existe

Para ser transparente: em alguns pontos esta contribuição **substitui** a implementação atual em vez de somar. Se preferir a sua, é só manter o arquivo/trecho do upstream (a lista abaixo diz quais) e descartar o restante.

| Tema | Upstream (v0.5.0) | Esta contribuição | Para ficar com a versão do upstream |
|---|---|---|---|
| Energia | Módulo **Energia** (`Module::Power`, `PowerPanel`) na barra e na Central | Módulo **Bateria** + **Menu do sistema** (desligar/reiniciar no menu); `power.rs` fica só com as ações | Manter `power.rs`, `Module::Power` e `PowerPanel`; não aplicar o módulo Bateria/Menu |
| Páginas de Configurações | Dock, Aparência, Animações, Barra do topo, Geral | Dock, Barra do topo, Janelas, Ferramentas, Mouse e teclado, Geral | Manter `settings.rs` do upstream; as opções novas (`extras.rs`) podem entrar em qualquer página |
| Barra em tela cheia / janela maximizada | Lógica atual da topbar | Esconde em tela cheia e usa cor sólida com janela maximizada (opcional) | Manter `topbar.rs` do upstream |
| Prévia das janelas | Só com 2+ janelas | Mesma regra por padrão; "uma janela" e "X" são opções (`preview_single`, `preview_close`) | Sem conflito: opções desligadas |
| Central de Controle | Cartão de energia | Cartão de bateria; cartão do papel de parede mantido | Manter `control.rs` do upstream |
| Painéis | — | Pontinhos nas células, abas com traço, contraste no destaque, colar texto | Sem conflito (acréscimos) |

Se o ideal for dividir, uma ordem sugerida de PRs menores seria: (1) painéis e colar texto, (2) `extras.rs` + traduções, (3) Janelas (minimizar/zonas/sombra), (4) módulos da barra, (5) ferramentas, (6) Energia → Bateria/Menu e reorganização das páginas. Posso reenviar assim se preferir.

## Capturas de tela

As imagens ficam em `docs/screenshots/` (dock, páginas de Configurações, módulos e painéis), geradas com dados genéricos.

## Consumo de memória e CPU

Medido no Windows 11 (dois monitores, um deles 4K), 75 s depois de abrir, sem painel aberto, somando o dock e o vigia que o reinicia. Versão nova com os 9 PRs juntos; original é a v0.5.0.

| Versão | Memória em uso | Memória privada | CPU parado |
|---|---|---|---|
| Original v0.5.0 | 87,0 MB | 34,5 MB | 0 % |
| Nova, tudo desligado (padrão) | 81,0 MB | 26,5 MB | 0 % |
| Nova, principais funções ligadas | 85,1 MB | 27,6 MB | 0 % |

Em uso (principais funções ligadas): parado 88,0 MB (27,3 privada); com painel aberto, de 94 a 102 MB (30 a 35 privada); 20 s depois de fechar, volta a 91–92 (28). Abrir e fechar todos os painéis 6 vezes seguidas terminou em 92,3 (28,9). A pré-visualização com Espaço é um processo à parte (39,4 MB aberta, 7,3 privada) e some ao fechar. Com 100 textos no histórico da área de transferência: 93,5 (29,8).

Limites: uma máquina, uma rodada por versão; não medi uso de dias nem a música ao lado do dock. O `.exe` da v0.5.0 está no ramo `arquivos-de-teste` do fork, ao lado da versão de teste.
