//! The sentences the quick-edit model learns from. The engine writes them itself: for each edit, the ways
//! a person might ask for it in English and in Portuguese, with and without a target, an amount, a number,
//! politeness and typing mistakes. The label comes with the sentence, so nothing has to be annotated.
use crate::{Example, OTHER, kind_index};

pub struct Rng(u64);
impl Rng {
    pub fn new(seed: u64) -> Rng {
        Rng(seed.wrapping_mul(0x9E3779B97F4A7C15) | 1)
    }
    pub fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
    pub fn below(&mut self, n: usize) -> usize {
        (self.next() % n.max(1) as u64) as usize
    }
    pub fn chance(&mut self, p: f64) -> bool {
        (self.next() % 10_000) as f64 / 10_000.0 < p
    }
    fn pick<'a>(&mut self, list: &[&'a str]) -> &'a str {
        list[self.below(list.len())]
    }
}

// {t} the part, {d} how much, {c} a colour, {q} new words, {a} something an application does
const EN: &[(&str, &[&str])] = &[
    ("move_left", &["move {t} {d} to the left", "move {t} left {d}", "{d} to the left", "left {d}", "more to the left", "shift {t} {d} left", "nudge {t} left", "push {t} {d} left", "{t} should be further left", "bring {t} {d} left", "{d} further left", "leftwards"]),
    ("move_right", &["move {t} {d} to the right", "move {t} right {d}", "{d} to the right", "right {d}", "more to the right", "shift {t} {d} right", "nudge {t} right", "push {t} {d} right", "{t} should be further right", "bring {t} {d} right", "{d} further right", "rightwards"]),
    ("move_up", &["move {t} {d} up", "move {t} {d} higher", "{d} higher", "up {d}", "raise {t} {d}", "shift {t} {d} up", "nudge {t} up", "{t} should sit higher", "bring {t} {d} up", "further up", "push {t} upwards", "lift {t} {d}"]),
    ("move_down", &["move {t} {d} down", "move {t} {d} lower", "{d} lower", "down {d}", "lower {t} {d}", "shift {t} {d} down", "nudge {t} down", "{t} should sit lower", "bring {t} {d} down", "further down", "push {t} downwards", "drop {t} down {d}"]),
    ("wider", &["make {t} {d} wider", "{d} wider", "widen {t} {d}", "increase the width {d}", "more width", "stretch {t} {d} horizontally", "{t} is too narrow", "too narrow", "needs to be {d} wider", "extend {t} sideways", "make {t} {d} broader", "set the width", "width"]),
    ("narrower", &["make {t} {d} narrower", "{d} narrower", "reduce the width {d}", "less width", "{t} is too wide", "too wide", "squeeze {t} {d} horizontally", "make {t} {d} thinner", "slimmer", "decrease the width {d}", "not so wide", "shrink the width {d}"]),
    ("taller", &["make {t} {d} taller", "{d} taller", "increase the height {d}", "more height", "{t} is too short", "stretch {t} {d} vertically", "needs more height", "extend {t} downwards", "set the height", "height", "give {t} {d} more height"]),
    ("shorter", &["make {t} {d} shorter", "{d} shorter", "reduce the height {d}", "less height", "{t} is too tall", "too tall", "squash {t} {d}", "not so tall", "decrease the height {d}", "shrink the height {d}", "less tall"]),
    ("bigger", &["make {t} {d} bigger", "{d} bigger", "{d} larger", "enlarge {t} {d}", "increase the size {d}", "scale {t} up {d}", "{t} is too small", "too small", "can't read {t}, too small", "bigger font", "increase the font size {d}", "larger text", "grow {t} {d}", "hard to read, make {t} {d} bigger", "size up {t}", "font size", "blow {t} up {d}", "twice as big", "double the size", "twice the size"]),
    ("smaller", &["make {t} {d} smaller", "{d} smaller", "shrink {t} {d}", "reduce the size {d}", "scale {t} down {d}", "{t} is too big", "too big", "too large", "smaller font", "decrease the font size {d}", "smaller text", "tinier", "size down {t}", "{t} takes too much room, make it {d} smaller", "less big", "half the size", "half as big", "halve the size"]),
    ("colour", &["make {t} {c}", "make {t} {c}", "make {t} {c}", "{c}", "change the colour to {c}", "change the color of {t} to {c}", "paint {t} {c}", "turn {t} {c}", "color {t} {c}", "{t} should be {c}", "use {c}", "in {c}", "{c} instead", "switch to {c}", "{c} background", "{c} fill", "set the colour to {c}", "i want {t} {c}", "{c} please", "go {c}", "recolour {t} {c}"]),
    ("text", &["rename {t} to {q}", "change the text to {q}", "make {t} say {q}", "say {q}", "{t} should say {q}", "call {t} {q}", "label {t} {q}", "set the label to {q}", "change the wording to {q}", "replace the text with {q}", "write {q}", "the title should be {q}", "text: {q}", "reword {t} to {q}", "{q} instead of this text", "put {Q}", "{Q}", "make it {Q}", "change it to say {q}"]),
    ("bolder", &["make {t} {d} bolder", "{d} bolder", "bold", "make {t} bold", "heavier", "thicker text", "more weight", "stronger text", "embolden {t}", "in bold", "bold text", "{d} heavier font", "{d} thicker font", "thicker letters"]),
    ("lighter", &["make {t} {d} lighter", "{d} lighter", "less bold", "not bold", "thinner text", "lighter weight", "unbold {t}", "regular weight", "remove the bold", "{d} less heavy", "thin font", "{d} thinner font", "thinner letters"]),
    ("rounder", &["make {t} {d} rounder", "{d} rounder", "round the corners {d}", "more rounded", "rounded corners", "increase the corner radius {d}", "softer corners", "pill shape", "more radius", "curvier", "round {t} off {d}", "corner radius", "{d} more rounded corners"]),
    ("sharper", &["make {t} {d} sharper", "sharp corners", "square corners", "less rounded", "no rounding", "reduce the corner radius {d}", "squarer", "remove the rounding", "{d} less round", "square {t} off", "less radius", "no rounded corners", "square off the corners {d}", "squarer corners", "straighter corners", "{d} sharper corners"]),
    ("fainter", &["make {t} {d} fainter", "{d} more transparent", "more see-through", "reduce the opacity {d}", "lower the opacity {d}", "fade {t} {d}", "dim {t} {d}", "less opaque", "{d} more subtle", "tone {t} down {d}", "semi transparent", "translucent", "opacity", "make {t} {d} more transparent", "more transparent", "{d} more translucent", "see-through"]),
    ("solider", &["make {t} {d} more opaque", "less transparent", "increase the opacity {d}", "fully opaque", "more solid", "not see-through", "less faded", "full opacity", "{d} more visible", "raise the opacity {d}", "no transparency", "{d} less see-through"]),
    ("pad_more", &["more padding", "add {d} more padding", "increase the padding {d}", "{d} more space inside", "more breathing room", "this feels cramped", "too cramped", "more inner space", "pad {t} {d} more", "give {t} some room inside", "{d} more room around the content", "padding"]),
    ("pad_less", &["less padding", "reduce the padding {d}", "{d} less space inside", "too much padding", "less inner space", "remove some padding", "more compact", "tighten {t} {d}", "decrease the padding {d}", "tighter", "{d} less room around the content", "no padding", "bring the content {d} closer to the edges", "content closer to the border"]),
    ("gap_more", &["more gap", "increase the gap {d}", "more space between the items", "{d} more spacing", "spread the items out {d}", "space them out {d}", "the items are too close", "more room between things", "bigger gaps", "wider spacing", "{d} more distance between the elements", "gap", "spread the contents {d} farther apart", "further apart", "more space between the rows", "push the items {d} apart"]),
    ("gap_less", &["less gap", "reduce the gap {d}", "less space between the items", "{d} less spacing", "bring the items closer {d}", "the items are too far apart", "closer together", "smaller gaps", "tighter spacing", "{d} less distance between the elements", "no gap"]),
    ("align_left", &["align {t} left", "left align", "left-aligned", "align to the left", "text on the left", "flush left", "justify left", "align the text left", "left alignment"]),
    ("align_center", &["center {t}", "centre {t}", "align center", "centered", "center the text", "in the middle", "middle align", "center-aligned", "align {t} to the centre", "centred text"]),
    ("align_right", &["align {t} right", "right align", "right-aligned", "align to the right", "text on the right", "flush right", "justify right", "align the text right", "right alignment"]),
    ("hide", &["hide {t}", "hide", "make {t} invisible", "don't show {t}", "do not show {t}", "{t} shouldn't be visible", "conceal {t}", "hide {t} for now", "make {t} hidden", "invisible", "stop showing {t}", "keep {t} out of view", "out of sight", "take {t} off the screen"]),
    ("delete", &["delete {t}", "delete", "remove {t}", "remove", "get rid of {t}", "erase {t}", "trash {t}", "kill {t}", "{t} can go", "take {t} out", "i don't need {t}", "delete {t} completely", "remove {t} from here", "bin {t}"]),
];

const PT: &[(&str, &[&str])] = &[
    ("move_left", &["move {t} {d} para a esquerda", "{d} mais para a esquerda", "mais pra esquerda", "pra esquerda {d}", "esquerda", "empurra {t} {d} pra esquerda", "arrasta {t} para a esquerda", "desloca {t} {d} à esquerda", "coloca {t} mais à esquerda", "chega {t} {d} pra esquerda", "joga {t} pra esquerda"]),
    ("move_right", &["move {t} {d} para a direita", "{d} mais para a direita", "mais pra direita", "pra direita {d}", "direita", "empurra {t} {d} pra direita", "arrasta {t} para a direita", "desloca {t} {d} à direita", "coloca {t} mais à direita", "chega {t} {d} pra direita", "joga {t} pra direita"]),
    ("move_up", &["move {t} {d} para cima", "{d} mais pra cima", "pra cima {d}", "sobe {t} {d}", "sobe", "mais acima", "coloca {t} mais acima", "levanta {t} {d}", "empurra {t} pra cima", "desloca {t} {d} para cima", "subir {t}"]),
    ("move_down", &["move {t} {d} para baixo", "{d} mais pra baixo", "pra baixo {d}", "desce {t} {d}", "desce", "mais abaixo", "coloca {t} mais abaixo", "abaixa {t} {d}", "empurra {t} pra baixo", "desloca {t} {d} para baixo", "descer {t}"]),
    ("wider", &["deixa {t} {d} mais largo", "{d} mais largo", "alarga {t} {d}", "aumenta a largura {d}", "mais largura", "estica {t} {d} na horizontal", "{t} está muito estreito", "muito estreito", "precisa ser {d} mais largo", "mais larga", "largura", "define a largura"]),
    ("narrower", &["deixa {t} {d} mais estreito", "{d} mais estreito", "diminui a largura {d}", "menos largura", "{t} está muito largo", "largo demais", "mais fino", "afina {t} {d}", "reduz a largura {d}", "mais estreita", "menos largo"]),
    ("taller", &["deixa {t} {d} mais alto", "{d} mais alto", "aumenta a altura {d}", "mais altura", "estica {t} {d} na vertical", "{t} está muito baixo", "mais alta", "precisa de mais altura", "altura", "define a altura"]),
    ("shorter", &["deixa {t} {d} mais baixo", "{d} mais baixo", "diminui a altura {d}", "menos altura", "{t} está muito alto", "alto demais", "mais baixa", "reduz a altura {d}", "menos alto"]),
    ("bigger", &["deixa {t} {d} maior", "{d} maior", "aumenta {t} {d}", "aumenta o tamanho {d}", "{t} está muito pequeno", "pequeno demais", "não dá pra ler, tá pequeno", "fonte maior", "aumenta a fonte {d}", "texto maior", "amplia {t} {d}", "cresce {t} {d}", "letra maior", "tamanho da fonte", "o dobro do tamanho", "duas vezes maior"]),
    ("smaller", &["deixa {t} {d} menor", "{d} menor", "diminui {t} {d}", "diminui o tamanho {d}", "{t} está muito grande", "grande demais", "fonte menor", "diminui a fonte {d}", "texto menor", "reduz {t} {d}", "encolhe {t} {d}", "letra menor", "metade do tamanho", "pela metade"]),
    ("colour", &["deixa {t} {c}", "deixa {t} {c}", "deixa {t} {c}", "{c}", "muda a cor para {c}", "muda a cor de {t} para {c}", "pinta {t} de {c}", "troca a cor para {c}", "cor {c}", "em {c}", "{t} deveria ser {c}", "usa {c}", "fundo {c}", "coloca {c}", "bota {t} em {c}", "quero {t} {c}", "{c} por favor", "passa pra {c}"]),
    ("text", &["muda o texto para {q}", "renomeia {t} para {q}", "troca o texto por {q}", "escreve {q}", "deve dizer {q}", "chama {t} de {q}", "altera o rótulo para {q}", "o título deve ser {q}", "texto: {q}", "põe {q} no lugar do texto", "coloca {Q}", "bota {Q}", "põe {Q}", "troca para {q}", "muda para dizer {q}", "o nome deve ser {q}"]),
    ("bolder", &["negrito", "em negrito", "deixa {t} em negrito", "{d} mais negrito", "mais grosso", "mais peso", "texto mais forte", "mais pesado", "coloca negrito", "fonte {d} mais pesada", "fonte {d} mais grossa", "letra mais grossa", "engrossa a fonte {d}"]),
    ("lighter", &["tira o negrito", "sem negrito", "menos negrito", "{d} mais leve", "texto mais fino", "peso menor", "mais leve", "remove o negrito", "fonte {d} mais leve", "fonte fina", "fonte {d} mais fina", "letra mais fina", "afina a fonte {d}"]),
    ("rounder", &["deixa {t} {d} mais arredondado", "{d} mais arredondado", "arredonda os cantos {d}", "cantos arredondados", "aumenta o raio {d}", "mais redondo", "cantos mais suaves", "borda mais redonda", "arredonda {t} {d}", "raio dos cantos"]),
    ("sharper", &["cantos retos", "menos arredondado", "sem arredondado", "diminui o raio {d}", "mais quadrado", "tira o arredondado", "cantos vivos", "{d} menos redondo", "deixa {t} quadrado", "sem cantos arredondados", "cantos mais retos", "cantos {d} mais quadrados", "cantos menos arredondados"]),
    ("fainter", &["deixa {t} {d} mais transparente", "{d} mais transparente", "diminui a opacidade {d}", "menos opaco", "mais apagado", "esmaece {t} {d}", "{d} mais sutil", "mais translúcido", "desbota {t}", "semi transparente", "opacidade"]),
    ("solider", &["deixa {t} {d} mais opaco", "menos transparente", "aumenta a opacidade {d}", "totalmente opaco", "mais sólido", "sem transparência", "menos apagado", "{d} mais visível", "opacidade total"]),
    ("pad_more", &["mais padding", "aumenta o padding {d}", "{d} mais espaço interno", "mais respiro", "está apertado", "muito apertado", "mais espaço por dentro", "mais folga", "mais margem interna", "{d} mais espaço em volta do conteúdo", "padding"]),
    ("pad_less", &["menos padding", "diminui o padding {d}", "{d} menos espaço interno", "mais compacto", "padding demais", "menos margem interna", "mais justo", "tira um pouco do padding", "aperta {t} {d}", "sem padding", "conteúdo {d} mais perto das bordas", "menos preenchimento"]),
    ("gap_more", &["mais espaçamento", "aumenta o espaçamento {d}", "mais espaço entre os itens", "{d} mais espaçado", "espalha os itens {d}", "separa mais os itens", "os itens estão muito juntos", "mais distância entre eles", "gap maior", "aumenta o gap {d}"]),
    ("gap_less", &["menos espaçamento", "diminui o espaçamento {d}", "menos espaço entre os itens", "{d} menos espaçado", "aproxima os itens {d}", "os itens estão muito separados", "mais juntos", "gap menor", "junta mais os itens", "diminui o gap {d}"]),
    ("align_left", &["alinha {t} à esquerda", "alinhado à esquerda", "alinhar à esquerda", "texto à esquerda", "alinhamento esquerdo", "encosta o texto na esquerda", "alinha o texto pela esquerda"]),
    ("align_center", &["centraliza {t}", "centralizado", "alinha ao centro", "no centro", "texto centralizado", "centralizar", "no meio", "alinha {t} no centro", "centra o texto"]),
    ("align_right", &["alinha {t} à direita", "alinhado à direita", "alinhar à direita", "texto à direita", "alinhamento direito", "encosta o texto na direita", "alinha o texto pela direita"]),
    ("hide", &["esconde {t}", "esconder", "oculta {t}", "não mostra {t}", "deixa {t} invisível", "ocultar", "esconde {t} por enquanto", "não quero ver {t}", "invisível", "para de mostrar {t}", "tira {t} de vista", "deixa {t} escondido"]),
    ("delete", &["apaga {t}", "apagar", "remove {t}", "exclui {t}", "deleta {t}", "tira {t} daqui", "joga {t} fora", "não preciso mais disso", "pode remover {t}", "excluir", "remover", "some com {t}", "elimina {t}"]),
];

const T_EN: &[&str] = &["it", "this", "this one", "that", "the button", "the title", "the text", "the card", "the box", "the image", "the label", "the heading", "the icon", "this thing", "the panel"];
const T_PT: &[&str] = &["isso", "isto", "esse aqui", "esse", "ele", "o botão", "o título", "o texto", "o card", "a caixa", "a imagem", "o rótulo", "o ícone", "o painel"];
const LITTLE_EN: &[&str] = &["a bit", "slightly", "a little", "a tad", "a touch", "just a bit", "a little bit", "somewhat", "a hair"];
const LOT_EN: &[&str] = &["much", "a lot", "way", "far", "a whole lot", "significantly", "really", "so much", "considerably"];
const LITTLE_PT: &[&str] = &["um pouco", "um pouquinho", "levemente", "ligeiramente", "só um pouco", "um tiquinho", "de leve", "um tico"];
const LOT_PT: &[&str] = &["muito", "bem", "bastante", "muito mesmo", "consideravelmente", "bem mais"];
const PRE_EN: &[&str] = &["please ", "can you ", "could you ", "pls ", "i want to ", "i'd like to ", "let's ", "just ", "hey, ", "ok now ", "now ", "maybe "];
const POST_EN: &[&str] = &[" please", " pls", " thanks", " now", "!", ".", " if you can"];
const PRE_PT: &[&str] = &["por favor ", "pode ", "consegue ", "quero ", "queria ", "preciso ", "vamos ", "só ", "agora ", "talvez "];
const POST_PT: &[&str] = &[" por favor", " pfv", " obrigado", " agora", "!", ".", " se der"];
const NUM_EN: &[&str] = &[" by 20", " by 10px", " 20 px", " by 30%", " to 200", " to 16", " 50%", " by 4", " to 320px", " 12", " to 0.5"];
const NUM_PT: &[&str] = &[" em 20", " 10px", " 20 px", " em 30%", " para 200", " para 16", " 50%", " em 4", " para 320px", " 12", " para 0.5"];
const WORDS: &[&str] = &["Save", "Send", "Cancel", "Next", "Sign in", "Get started", "Continue", "Buy now", "Add task", "Dashboard", "Welcome back", "Submit", "Done", "Settings", "Search", "Hello", "New deal", "Salvar", "Enviar", "Cancelar", "Próximo", "Entrar", "Começar", "Continuar", "Comprar", "Adicionar tarefa", "Painel", "Bem-vindo", "Concluir", "Configurações", "Buscar", "Olá", "Novo cliente"];

// Words a part might be made to say: the model must learn that what follows "say" or "para" can be anything.
const POOL: &[&str] = &["save", "send", "cancel", "next", "back", "sign", "in", "get", "started", "continue", "buy", "now", "add", "task", "dashboard", "welcome", "submit", "done", "settings", "search", "hello", "new", "deal", "download", "report", "open", "close", "view", "all", "more", "details", "learn", "try", "free", "upgrade", "plan", "team", "invoice", "order", "checkout", "profile", "account", "help", "today", "total", "results", "overview", "create", "project", "share", "export", "delete", "edit", "my", "your", "our", "the", "a", "to", "for",
    "salvar", "enviar", "cancelar", "próximo", "voltar", "entrar", "começar", "continuar", "comprar", "agora", "adicionar", "tarefa", "painel", "bem-vindo", "concluir", "configurações", "buscar", "olá", "novo", "cliente", "baixar", "relatório", "abrir", "fechar", "ver", "tudo", "mais", "detalhes", "saiba", "grátis", "plano", "equipe", "fatura", "pedido", "perfil", "conta", "ajuda", "hoje", "total", "resultados", "resumo", "criar", "projeto", "compartilhar", "exportar", "editar", "meu", "seu", "nosso", "o", "de", "para"];

/// How often each edit is asked for, roughly: colour and words far more than corner radius.
fn weight(kind: &str) -> usize {
    match kind { "colour" => 6, "text" | "bigger" | "smaller" => 3, "wider" | "narrower" | "delete" | "hide" | "move_left" | "move_right" | "move_up" | "move_down" => 2, _ => 1 }
}

/// Colour words by the colour they land on: (index in COLOURS, English, Portuguese).
const COLOUR_WORDS: &[(u8, &[&str], &[&str])] = &[
    (1, &["red", "bright red", "reddish", "crimson", "coral", "dark red", "a red"], &["vermelho", "vermelha", "avermelhado", "vermelho vivo", "coral"]),
    (2, &["green", "greenish", "emerald", "light green", "dark green"], &["verde", "esverdeado", "verde claro", "verde escuro"]),
    (3, &["blue", "bluish", "navy", "sky blue", "light blue", "dark blue"], &["azul", "azulado", "azul claro", "azul escuro", "azul marinho"]),
    (4, &["orange", "the accent colour", "accent", "the brand colour", "terracotta"], &["laranja", "alaranjado", "a cor de destaque", "destaque", "cor da marca"]),
    (5, &["yellow", "amber", "gold", "golden", "yellowish"], &["amarelo", "amarela", "âmbar", "dourado", "amarelado"]),
    (6, &["grey", "gray", "greyish", "light grey", "dark gray", "neutral grey"], &["cinza", "acinzentado", "cinzento", "cinza claro", "cinza escuro"]),
    (7, &["white", "pure white"], &["branco", "branca"]),
    (8, &["black", "pure black"], &["preto", "preta"]),
];

const DO_EN: &[&str] = &["add a new task", "open the settings page", "delete the finished tasks", "remove completed items from the list", "clear the list", "save the form", "send the message", "filter the list by status", "sort the table by date", "show only overdue items", "hide the row when it is done", "toggle dark mode", "count the open deals", "summarise the notes", "write a reply with AI", "generate a description", "translate the text", "go to the next screen", "open the dashboard", "mark the task as done", "duplicate the record", "export to csv", "search the contacts", "start a timer", "show a confirmation", "add an icon before the text", "add a button next to it", "put a chart below", "add a subtitle under it", "connect it to stripe", "load real data", "colour the rows by status", "turn red when overdue", "show the total", "show the user's name", "show today's date", "update the counter", "increase the counter by one", "select the row", "open a menu", "close the dialog", "delete the selected customer", "remove the last message", "hide the sidebar when the window is small", "make the list bigger when there are more items", "change the text when it is clicked", "move the card to the next column", "move the task to done", "show the text in green if it is paid", "add a field for the email", "add padding to every card in the list", "make all the titles bold", "rename every task", "log the user in", "upload a file", "play a sound", "copy the link", "refresh the data", "ask for a name first"];
const DO_PT: &[&str] = &["adicionar uma nova tarefa", "abrir a página de configurações", "apagar as tarefas concluídas", "remover os itens concluídos da lista", "limpar a lista", "salvar o formulário", "enviar a mensagem", "filtrar a lista por status", "ordenar a tabela por data", "mostrar só os atrasados", "esconder a linha quando estiver concluída", "alternar o modo escuro", "contar os negócios abertos", "resumir as notas", "escrever uma resposta com IA", "gerar uma descrição", "traduzir o texto", "ir para a próxima tela", "abrir o painel", "marcar a tarefa como concluída", "duplicar o registro", "exportar para csv", "buscar nos contatos", "iniciar um cronômetro", "mostrar uma confirmação", "adicionar um ícone antes do texto", "adicionar um botão ao lado", "colocar um gráfico abaixo", "conectar com o stripe", "carregar dados reais", "colorir as linhas por status", "ficar vermelho quando atrasar", "mostrar o total", "mostrar o nome do usuário", "atualizar o contador", "somar um no contador", "abrir um menu", "fechar o diálogo", "apagar o cliente selecionado", "remover a última mensagem", "esconder a barra lateral quando a janela for pequena", "mudar o texto quando for clicado", "mover o card para a próxima coluna", "mover a tarefa para concluído", "mostrar o texto em verde se estiver pago", "adicionar um campo para o email", "deixar todos os títulos em negrito", "fazer login", "enviar um arquivo", "copiar o link", "atualizar os dados", "pedir um nome antes"];
const FRAME_EN: &[&str] = &["when clicked, {a}", "on click {a}", "this should {a}", "{a} when pressed", "{a}", "{a}", "clicking it should {a}", "i want it to {a}", "it needs to {a}", "{a} on hover", "can it {a}?", "{a} automatically", "use AI to {a}", "after saving, {a}"];
const FRAME_PT: &[&str] = &["ao clicar, {a}", "quando clicar {a}", "isso deveria {a}", "{a} ao pressionar", "{a}", "{a}", "clicar aqui deve {a}", "quero que isso possa {a}", "precisa {a}", "dá pra {a}?", "{a} automaticamente", "usa IA para {a}", "depois de salvar, {a}"];
const LOOSE_EN: &[&str] = &["why is this here", "what does this do", "explain this", "make it work", "fix it", "make it look better", "redesign this", "make it pop", "undo that", "this is broken", "it does nothing", "what is this for", "improve this", "make it nicer", "something is off here", "help", "add a tooltip", "add a shadow", "make it a link", "turn this into a dropdown", "swap it with the one below", "duplicate it", "add another one like this", "make it responsive", "animate it", "make it blink"];
const LOOSE_PT: &[&str] = &["por que isso está aqui", "o que isso faz", "explica isso", "faz funcionar", "conserta isso", "deixa mais bonito", "redesenha isso", "desfaz isso", "isso está quebrado", "não faz nada", "pra que serve isso", "melhora isso", "tem algo errado aqui", "ajuda", "adiciona uma dica", "adiciona uma sombra", "transforma em link", "transforma isso em um menu", "troca com o de baixo", "duplica isso", "adiciona outro igual", "anima isso", "faz piscar"];


// A change said as a verb and a property: "reduce the corner radius", "aumenta o peso da fonte".
// (property, the edit when it goes up, the edit when it goes down)
const PROP_EN: &[(&str, &str, &str)] = &[
    ("the width", "wider", "narrower"), ("the height", "taller", "shorter"), ("the size", "bigger", "smaller"), ("the font size", "bigger", "smaller"), ("the text size", "bigger", "smaller"), ("the font", "bigger", "smaller"),
    ("the weight", "bolder", "lighter"), ("the font weight", "bolder", "lighter"), ("the weight of the font", "bolder", "lighter"),
    ("the corner radius", "rounder", "sharper"), ("the radius", "rounder", "sharper"), ("the rounding", "rounder", "sharper"), ("the border radius", "rounder", "sharper"), ("the radius of the corners", "rounder", "sharper"),
    ("the opacity", "solider", "fainter"), ("the transparency", "fainter", "solider"),
    ("the padding", "pad_more", "pad_less"), ("the inner padding", "pad_more", "pad_less"), ("the inner spacing", "pad_more", "pad_less"), ("the space around the content", "pad_more", "pad_less"),
    ("the gap", "gap_more", "gap_less"), ("the spacing", "gap_more", "gap_less"), ("the space between the items", "gap_more", "gap_less"), ("the gap between its items", "gap_more", "gap_less"), ("the spacing between the children", "gap_more", "gap_less"), ("the gaps", "gap_more", "gap_less"), ("the space between the rows", "gap_more", "gap_less"), ("the distance between the elements", "gap_more", "gap_less"),
];
const PROP_PT: &[(&str, &str, &str)] = &[
    ("a largura", "wider", "narrower"), ("a altura", "taller", "shorter"), ("o tamanho", "bigger", "smaller"), ("o tamanho da fonte", "bigger", "smaller"), ("a fonte", "bigger", "smaller"), ("a letra", "bigger", "smaller"),
    ("o peso", "bolder", "lighter"), ("o peso da fonte", "bolder", "lighter"), ("o peso da letra", "bolder", "lighter"),
    ("o raio", "rounder", "sharper"), ("o raio dos cantos", "rounder", "sharper"), ("o arredondamento", "rounder", "sharper"), ("o raio da borda", "rounder", "sharper"),
    ("a opacidade", "solider", "fainter"), ("a transparência", "fainter", "solider"),
    ("o padding", "pad_more", "pad_less"), ("o espaçamento interno", "pad_more", "pad_less"), ("o respiro", "pad_more", "pad_less"), ("o espaço em volta do conteúdo", "pad_more", "pad_less"), ("o preenchimento", "pad_more", "pad_less"), ("o preenchimento interno", "pad_more", "pad_less"),
    ("o gap", "gap_more", "gap_less"), ("o espaçamento", "gap_more", "gap_less"), ("o espaço entre os itens", "gap_more", "gap_less"), ("a distância entre os itens", "gap_more", "gap_less"), ("os espaços entre os elementos", "gap_more", "gap_less"),
];
const UP_EN: &[&str] = &["increase", "raise", "bump up", "boost", "add to", "more of", "up", "turn up", "grow", "push up"];
const DOWN_EN: &[&str] = &["decrease", "reduce", "lower", "cut", "trim", "less of", "drop", "turn down", "shrink", "bring down", "cut back", "shave a bit off", "take some off"];
const UP_PT: &[&str] = &["aumenta", "aumentar", "sobe", "eleva", "coloca mais em", "dá mais em", "cresce", "amplia"];
const DOWN_PT: &[&str] = &["diminui", "diminuir", "reduz", "reduzir", "baixa", "corta", "tira um pouco de", "encolhe", "abaixa", "tira de", "tira um pouco de"];
const OF_EN: &[&str] = &["", "", "of this", "of it", "of the button", "of this card", "of the title", "here", "on this"];
const OF_PT: &[&str] = &["", "", "disso", "desse card", "desse botão", "desse título", "dessa caixa", "aqui", "dele"];

// A complaint about how it is now asks for the opposite: "too square" wants rounder.
const TOO_EN: &[(&str, &str)] = &[
    ("narrow", "wider"), ("skinny", "wider"), ("wide", "narrower"), ("broad", "narrower"), ("short", "taller"), ("low in height", "taller"), ("tall", "shorter"), ("small", "bigger"), ("tiny", "bigger"), ("hard to read", "bigger"), ("big", "smaller"), ("large", "smaller"), ("huge", "smaller"),
    ("thin for a font", "bolder"), ("light for text", "bolder"), ("heavy", "lighter"), ("bold", "lighter"), ("square", "rounder"), ("boxy", "rounder"), ("sharp at the corners", "rounder"), ("round", "sharper"), ("rounded", "sharper"),
    ("transparent", "solider"), ("faded", "solider"), ("faint", "solider"), ("see-through", "solider"), ("washed out", "solider"), ("opaque", "fainter"), ("solid", "fainter"),
    ("cramped", "pad_more"), ("tight inside", "pad_more"), ("squeezed against the edges", "pad_more"), ("padded", "pad_less"), ("roomy inside", "pad_less"), ("airy inside", "pad_less"),
    ("crammed together", "gap_more"), ("close together", "gap_more"), ("packed", "gap_more"), ("spread out", "gap_less"), ("far apart", "gap_less"),
    ("far left", "move_right"), ("far to the left", "move_right"), ("far right", "move_left"), ("far to the right", "move_left"), ("high up", "move_down"), ("low down", "move_up"),
];
const TOO_PT: &[(&str, &str)] = &[
    ("estreito", "wider"), ("estreita", "wider"), ("largo", "narrower"), ("larga", "narrower"), ("baixo", "taller"), ("curto", "taller"), ("alto", "shorter"), ("comprido", "shorter"), ("pequeno", "bigger"), ("pequena", "bigger"), ("minúsculo", "bigger"), ("difícil de ler", "bigger"), ("grande", "smaller"), ("enorme", "smaller"),
    ("fino na letra", "bolder"), ("fina na fonte", "bolder"), ("pesado", "lighter"), ("grosso", "lighter"), ("quadrado", "rounder"), ("reto nos cantos", "rounder"), ("redondo", "sharper"), ("arredondado", "sharper"),
    ("transparente", "solider"), ("apagado", "solider"), ("desbotado", "solider"), ("translúcido", "solider"), ("opaco", "fainter"), ("sólido", "fainter"),
    ("apertado", "pad_more"), ("espremido", "pad_more"), ("colado nas bordas", "pad_more"), ("folgado", "pad_less"), ("com padding sobrando", "pad_less"),
    ("grudado", "gap_more"), ("com os itens colados", "gap_more"), ("com tudo junto", "gap_more"), ("espalhado", "gap_less"), ("com os itens longe", "gap_less"),
    ("pra esquerda", "move_right"), ("à esquerda", "move_right"), ("pra direita", "move_left"), ("à direita", "move_left"), ("pra cima", "move_down"), ("pra baixo", "move_up"),
];
const FRAME_TOO_EN: &[&str] = &["{t} is {d} too {a}", "{d} too {a}", "{t} looks {d} too {a}", "{t} feels {d} too {a}", "it's {d} too {a}", "this is {d} too {a}", "too {a}", "{t} seems {d} too {a} to me"];
const FRAME_TOO_PT: &[&str] = &["{t} está {d} {a} demais", "{d} {a} demais", "{t} tá {d} {a} demais", "{t} ficou {d} {a} demais", "tá muito {a}", "{t} está muito {a}", "muito {a}", "{a} demais", "achei {t} {d} {a} demais"];
const TOO_LITTLE_EN: &[&str] = &["a bit", "slightly", "a little", "a touch", "just a bit"];
const TOO_LOT_EN: &[&str] = &["way", "far", "much", "really", "so much"];
const TOO_LITTLE_PT: &[&str] = &["um pouco", "um pouquinho", "levemente", "só um pouco"];
const TOO_LOT_PT: &[&str] = &["muito", "bem", "absurdamente"];

// A simple edit with a condition is no longer a simple edit: it is behaviour, and goes to an agent.
const WHEN_EN: &[&str] = &[" on hover", " when clicked", " when it is selected", " only when the cart is empty", " if the user is logged in", " after 3 seconds", " on mobile", " on small screens", " while loading", " when disabled", " for admins only", " when the list is empty", " as the page scrolls", " when overdue", " until the form is valid", " depending on the status", " automatically", " based on the data", " for every item", " for all the cards", " only while it is focused", " when the pointer is over it", " once the image loads", " on big screens only", " when there is an error", " if it is empty", " every time it changes"];
const WHEN_FIRST_EN: &[&str] = &["when hovered, ", "on click, ", "if it is empty, ", "after saving, ", "only on mobile, ", "while it loads, ", "when the user logs in, ", "on error, "];
const WHEN_PT: &[&str] = &[" ao passar o mouse", " quando clicar", " quando estiver selecionado", " só quando o carrinho estiver vazio", " se o usuário estiver logado", " depois de 3 segundos", " no celular", " em telas pequenas", " enquanto carrega", " quando estiver desativado", " só para administradores", " quando a lista estiver vazia", " ao rolar a página", " quando atrasar", " dependendo do status", " automaticamente", " conforme os dados", " para todos os itens", " em todos os cards", " apenas no celular", " quando tiver foco", " quando der erro", " se estiver vazio", " só em tela grande", " quando perder o foco", " depois que a imagem carregar"];
const WHEN_FIRST_PT: &[&str] = &["ao clicar, ", "quando passar o mouse, ", "se estiver vazio, ", "depois de salvar, ", "só no celular, ", "enquanto carrega, ", "quando der erro, "];

const ASK_EN: &[&str] = &["why is {t} so small?", "why is {t} so wide?", "why is {t} off-center?", "why is {t} red?", "how wide is {t}?", "how tall is {t}?", "how big is {t}?", "what colour is {t}?", "what is the padding of {t}?", "what font is this?", "is {t} centered?", "is {t} bold?", "can {t} be wider?", "what size is the text?", "which colour is the background?", "does {t} have rounded corners?", "why is there so much space here?", "is {t} hidden somewhere?", "how much gap is there between the items?", "what is the opacity of {t}?",
    "add a badge to the top right of {t}", "add an icon to the left of the text", "add a shadow to {t}", "add a border", "add a tooltip", "add a divider below", "add another button to the right", "add a counter above the title", "put a small label under it", "add an image on the left", "insert a link next to it",
    "rotate {t} by 90 degrees", "spin {t}", "make the animation faster", "slow the animation down a lot", "flip {t}", "make {t} bounce", "make the transition slower", "blur the background", "add a gradient", "underline the text", "make it italic", "use a different font", "use a serif font", "uppercase the text", "swap {t} with the one on the right", "put {t} before the title", "move {t} into the other card", "move {t} to the next column", "move {t} to the done list"];
const ASK_PT: &[&str] = &["por que {t} tá tão pequeno?", "por que {t} está tão largo?", "por que {t} está fora do centro?", "por que {t} é vermelho?", "qual é a largura d{t}?", "qual a altura disso?", "qual é a cor desse fundo?", "quanto de padding tem aqui?", "que fonte é essa?", "{t} está centralizado?", "{t} está em negrito?", "dá pra deixar mais largo?", "qual o tamanho do texto?", "tem cantos arredondados aqui?", "por que tem tanto espaço aqui?", "qual a opacidade disso?",
    "adiciona um selo no canto superior direito", "coloca outro botão ao lado deste", "coloca um ícone à esquerda do texto", "adiciona uma sombra", "adiciona uma borda", "põe uma dica", "adiciona um divisor abaixo", "bota um contador acima do título", "coloca uma legenda embaixo", "adiciona uma imagem à esquerda", "insere um link ao lado",
    "gira {t} 90 graus", "roda {t}", "acelera um pouco a animação", "deixa a animação muito mais lenta", "inverte {t}", "faz {t} pular", "deixa a transição mais lenta", "desfoca o fundo", "adiciona um degradê", "sublinha o texto", "deixa em itálico", "usa outra fonte", "deixa o texto em maiúsculas", "troca {t} com o da direita", "coloca {t} antes do título", "move {t} para o outro card", "move {t} para a próxima coluna", "move {t} pra lista de concluídos"];

fn typo(s: &str, rng: &mut Rng) -> String {
    let mut c: Vec<char> = s.chars().collect();
    let places: Vec<usize> = (1..c.len().saturating_sub(1)).filter(|&i| c[i].is_alphabetic() && c[i + 1].is_alphabetic()).collect();
    if places.is_empty() {
        return s.to_string();
    }
    let at = places[rng.below(places.len())];
    match rng.below(3) {
        0 => { c.remove(at); }
        1 => c.swap(at, at + 1),
        _ => c.insert(at, c[at]),
    }
    c.into_iter().collect()
}

fn tidy(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ").replace(" ,", ",").replace(" ?", "?")
}

fn takes_number(k: &str) -> bool {
    !matches!(k, "colour" | "text" | "bolder" | "lighter" | "align_left" | "align_center" | "align_right" | "hide" | "delete")
}

/// One simple edit, said one of three ways: a phrase of its own, a verb and a property, or a complaint.
fn simple(rng: &mut Rng, pt: bool) -> (String, [u8; 3]) {
    let mut label = [0u8; 3];
    // people mostly say "it" or "this"
    let target = match rng.below(10) { 0 | 1 => "", 2..=5 => rng.pick(if pt { &["isso", "isto", "esse", "ele"][..] } else { &["it", "this", "it", "that"][..] }), _ => rng.pick(if pt { T_PT } else { T_EN }) };
    let degree = |rng: &mut Rng, little: &[&'static str], lot: &[&'static str]| -> (&'static str, u8) {
        match rng.below(4) {
            0 => (rng.pick(little), 1),
            1 => (rng.pick(lot), 2),
            _ => ("", 0),
        }
    };
    let way = rng.below(100);
    let mut s;
    if way < 22 {
        let props = if pt { PROP_PT } else { PROP_EN };
        let (prop, up_kind, down_kind) = props[rng.below(props.len())];
        let up = rng.chance(0.5);
        let kind = if up { up_kind } else { down_kind };
        label[0] = kind_index(kind).unwrap_or(OTHER) as u8;
        let verb = rng.pick(match (pt, up) { (false, true) => UP_EN, (false, false) => DOWN_EN, (true, true) => UP_PT, (true, false) => DOWN_PT });
        let of = rng.pick(if pt { OF_PT } else { OF_EN });
        let numbered = rng.chance(0.22);
        let (word, amount) = if numbered { ("", 0) } else if pt { degree(rng, LITTLE_PT, &["muito", "bastante", "bem"]) } else { degree(rng, LITTLE_EN, &["a lot", "significantly", "considerably", "much"]) };
        label[1] = amount;
        s = match rng.below(3) {
            0 => format!("{verb} {prop} {of} {word}"),
            1 => format!("{verb} {word} {prop} {of}"),
            _ => format!("{word} {verb} {prop} {of}"),
        };
        if numbered {
            s.push_str(rng.pick(if pt { NUM_PT } else { NUM_EN }));
        }
    } else if way < 36 {
        let table = if pt { TOO_PT } else { TOO_EN };
        let (state, kind) = table[rng.below(table.len())];
        label[0] = kind_index(kind).unwrap_or(OTHER) as u8;
        s = rng.pick(if pt { FRAME_TOO_PT } else { FRAME_TOO_EN }).replace("{a}", state).replace("{t}", target);
        if s.contains("{d}") {
            let (word, amount) = if pt { degree(rng, TOO_LITTLE_PT, TOO_LOT_PT) } else { degree(rng, TOO_LITTLE_EN, TOO_LOT_EN) };
            s = s.replace("{d}", word);
            label[1] = amount;
        }
    } else {
        let table = if pt { PT } else { EN };
        let total: usize = table.iter().map(|(k, _)| weight(k)).sum();
        let mut at = rng.below(total);
        let (kind, patterns) = *table.iter().find(|(k, _)| { let w = weight(k); if at < w { true } else { at -= w; false } }).unwrap_or(&table[0]);
        label[0] = kind_index(kind).unwrap_or(OTHER) as u8;
        s = rng.pick(patterns).replace("{t}", target);
        let numbered = takes_number(kind) && rng.chance(0.14);
        if s.contains("{d}") {
            let (word, amount) = if numbered { ("", 0) } else if pt { degree(rng, LITTLE_PT, LOT_PT) } else { degree(rng, LITTLE_EN, LOT_EN) };
            s = s.replace("{d}", word);
            label[1] = amount;
        }
        if numbered {
            s.push_str(rng.pick(if pt { NUM_PT } else { NUM_EN }));
        }
        if s.contains("{c}") {
            if rng.chance(0.06) {
                s = s.replace("{c}", ["#ff8800", "#1d4ed8", "#0f0", "#222222"][rng.below(4)]);
            } else {
                let (index, en, ptw) = COLOUR_WORDS[rng.below(COLOUR_WORDS.len())];
                s = s.replace("{c}", rng.pick(if pt { ptw } else { en }));
                label[2] = index;
            }
        }
        if s.contains("{q}") || s.contains("{Q}") {
            let made: String;
            let words = if rng.chance(0.5) { rng.pick(WORDS) } else {
                let n = 1 + rng.below(3);
                let mut w: Vec<String> = (0..n).map(|_| rng.pick(POOL).to_string()).collect();
                if let Some(c) = w[0].chars().next() { w[0] = c.to_uppercase().collect::<String>() + &w[0][c.len_utf8()..]; }
                made = w.join(" ");
                made.as_str()
            };
            let quoted = format!("\"{words}\"");
            s = s.replace("{Q}", &quoted).replace("{q}", if rng.chance(0.6) { &quoted } else { words });
        }
    }
    (tidy(&s), label)
}

/// `n` labelled sentences, the same for the same seed.
pub fn sentences(n: usize, seed: u64) -> Vec<Example> {
    let mut rng = Rng::new(seed);
    let mut out = Vec::with_capacity(n);
    while out.len() < n {
        let pt = rng.chance(0.5);
        let (pre, post) = if pt { (PRE_PT, POST_PT) } else { (PRE_EN, POST_EN) };
        let other = [OTHER as u8, 0, 0];
        let way = rng.below(100);
        let (mut s, label) = if way < 11 {
            let s = if rng.chance(0.25) { rng.pick(if pt { LOOSE_PT } else { LOOSE_EN }).to_string() } else { rng.pick(if pt { FRAME_PT } else { FRAME_EN }).replace("{a}", rng.pick(if pt { DO_PT } else { DO_EN })) };
            (s, other)
        } else if way < 21 {
            // a simple edit under a condition
            let (s, _) = simple(&mut rng, pt);
            let s = if rng.chance(0.25) { format!("{}{s}", rng.pick(if pt { WHEN_FIRST_PT } else { WHEN_FIRST_EN })) } else { format!("{s}{}", rng.pick(if pt { WHEN_PT } else { WHEN_EN })) };
            (s, other)
        } else if way < 28 {
            let target = rng.pick(if pt { T_PT } else { T_EN });
            (rng.pick(if pt { ASK_PT } else { ASK_EN }).replace("{t}", target), other)
        } else {
            simple(&mut rng, pt)
        };
        if rng.chance(0.28) {
            s = format!("{}{s}", rng.pick(pre));
        }
        if rng.chance(0.15) {
            s.push_str(rng.pick(post));
        }
        s = tidy(&s);
        if rng.chance(0.16) {
            s = typo(&s, &mut rng);
        }
        if rng.chance(0.25) {
            let mut c = s.chars();
            if let Some(f) = c.next() {
                s = f.to_uppercase().collect::<String>() + c.as_str();
            }
        }
        if !s.is_empty() {
            out.push((s, label));
        }
    }
    out
}
