### Português do Brasil. Espelha en-CA/rox.ftl chave por chave; o
### teste de paridade em rox-i18n garante isso. As chaves são
### kebab-case com prefixo de superfície; a descrição de uma linha é
### um atributo da mensagem do rótulo.

## Language

# Which language this file is in. An imported file is read by these two:
# language-code is the language's BCP 47 tag, like sv, pt-BR or zh-Hans, and
# language-name is the language's own name for itself.
language-code = pt-BR
language-name = Português

## Shared widgets
tracking-title = Acompanhamento
tracking-follow = Seguir reprodução
tracking-select = Selecionar o que está tocando
tracking-resume = Retomar quando ocioso
tracking-smooth = Rolagem suave
align-row = Alinhamento
    .description = Onde o conteúdo fica quando o painel tem espaço de sobra
valign-row = Alinhamento vertical
    .description = Onde o conteúdo fica quando o painel tem altura de sobra
valign-top = Topo
valign-middle = Meio
valign-bottom = Base
letter-rail-compact = Barra compacta
    .description = Limita a barra a uma única linha que rola em vez de quebrar
letter-rail-side = Posição da barra
    .description = Em qual borda da parede a barra fica
toast-copied = Copiado para a área de transferência
settings-file-reset = Não foi possível ler { $file }, então essas configurações foram redefinidas. O arquivo antigo fica ao lado como { $copy }
settings-file-held = Não foi possível abrir { $file }: { $reason }. Ele fica como está, e as alterações nele não serão salvas até a próxima inicialização.
settings-file-waiting = Não é possível ler { $file } agora. Suas alterações ficam retidas, e se ainda não puder ser lido quando o rox fechar, o rox restaura as últimas configurações que funcionavam com suas alterações aplicadas e guarda o arquivo ilegível como cópia.
settings-file-reset-kept = Não foi possível ler { $file }, então essas configurações foram redefinidas, exceto as alterações que o rox guardava para ele. O arquivo antigo fica ao lado como { $copy }
settings-file-accounts-off = As buscas online ficam desativadas até serem ativadas de novo em Configurações.
settings-data-folder-unusable = Não é possível usar a pasta de dados { $path }: { $reason }. As alterações nas configurações não serão salvas.
settings-file-save-failed = Não foi possível salvar { $file }: { $reason }. As próximas alterações também podem não ser salvas.
matcher-section-matches = Correspondências

## Panel source and search rows
source-track = Faixa
    .description = Seguir o que está tocando, ou o que está selecionado na biblioteca
source-follow-playing = Seguir reprodução
source-follow-selection = Seguir seleção
source-playing = Tocando
source-selected = Selecionado
query-search = Busca
query-search-box = Campo de busca
    .description = Mostrar o campo de busca; a consulta só vale enquanto ele aparece
query-source = Fonte da busca
    .description = Seguir a busca compartilhada, filtrar pelo campo do próprio painel, ou mostrar o que outro painel tem selecionado
query-source-shared = Compartilhada
query-source-own = Própria
query-source-selection = Seleção

## Signals and routes
signal-source = Fonte
signal-kind-band = Banda
    .description = Segue a energia de uma faixa de frequência
signal-kind-level = Nível
    .description = Segue o volume da mistura inteira
signal-kind-onset = Onset
    .description = Pulsa a cada golpe na faixa
signal-kind-trigger = Gatilho
    .description = Pulsa quando a faixa atinge o limiar
signal-kind-total = Total
    .description = Sobe enquanto outro sinal está alto e recomeça do 0 ao chegar a 1
signal-kind-track = Nova faixa
    .description = Pulsa quando uma nova faixa de música começa

# A signal's name until the user gives it one, worded from its source.
# $range is a band's span in hertz, the unit written once when both ends
# share it; $rate is a total's laps a second.
signal-range = { $lo }–{ $hi }
signal-label-band = { signal-kind-band } { $range }
signal-label-onset = { signal-kind-onset } { $range }
signal-label-trigger = { signal-kind-trigger } { $range }
signal-label-total = { signal-kind-total } { $rate }/s
signal-label-total-of = { signal-kind-total } de { $signal }, { $rate }/s

signal-response = Resposta
signal-response-pulse = Quanto tempo cada pulso ressoa antes de se apagar
signal-response-drift = 0 gruda na música, 100 vem arrastado atrás dela
signal-threshold = Limiar
signal-threshold-trigger = O volume que a faixa precisa atingir para pulsar. Ela tem que voltar a ficar abaixo antes de pulsar de novo
signal-threshold-gate = Tudo que for mais baixo conta como zero
signal-kind-beat = Batida
    .description = Pulsa a cada batida na faixa, mesmo com música densa e alta
signal-label-beat = { signal-kind-beat } { $range }
signal-threshold-beat = Batidas mais fracas não contam
signal-low-bound = Limite inferior
signal-high-bound = Limite superior
signal-adds-up = Soma
signal-aggregate-nothing = Nada para seguir
signal-aggregate-pick = Escolha um sinal
signal-aggregate-alone = Não há outro sinal no conjunto para somar, então este fica em zero. Adicione um e ele aparece na lista.
signal-aggregate-unpicked = Nada escolhido, então este total fica em zero. Escolha um sinal acima.
signal-rate = Taxa
    .description = Voltas por segundo com a entrada no máximo; passa de 1, volta para 0 e continua subindo, o que um shader lê como fase
signal-reset-on-track = Zerar a cada faixa
    .description = Voltar a zero quando uma música nova começa, para que uma fase não comece a partir do total da anterior
signal-flush = Esvaziar
    .description = Mandar de volta a zero agora. Ele escoa aos poucos em vez de saltar, para que nada que o siga dê um pulo
signal-routes-in-panel = { $count ->
    [one] { $count } rota neste painel
   *[other] { $count } rotas neste painel
}
route-header = Rota
route-signal = Sinal
    .description = Qual sinal compartilhado esta rota segue; ajustar aqui ajusta todas as rotas nele
route-new-signal = Novo sinal
route-shared-note = Compartilhado por todas as rotas neste sinal
route-signal-gone = O sinal desta rota sumiu; o controle mantém o valor da barra até que outro seja escolhido acima.
route-range-note = Faixa apenas para este parâmetro
route-quiet = Quieto
    .description = O que o controle lê no silêncio, como fração do próprio ajuste
route-loud = Alto
    .description = O que ele lê com o sinal cheio; 100% é o valor da própria barra, abaixo de Quieto modula para baixo
route-slot = Slot
    .description = Qual dos dezesseis slots de sinal do shader esta rota preenche
route-slot-quiet-description = O que o slot lê no silêncio
route-slot-loud-description = O que ele lê com o sinal cheio; abaixo de Quieto o slot roda ao contrário
route-slot-signal-description = Qual sinal compartilhado esta rota segue
route-slot-signal-gone = O sinal desta rota sumiu; o slot lê zero até que outro seja escolhido.
route-add = Adicionar rota
route-unrouted = Sem rota
route-pick-slot = Escolha um slot
route-pick-signal = Escolha um sinal
route-no-signal = sem sinal
route-no-signals-yet = Ainda não há sinais para seguir. Crie um e ele aparece aqui; até lá o slot lê zero.
route-open-signals = Abrir sinais
route-create-signal = Criar novo sinal

## Panel settings window
panel-settings = Configurações do painel
panel-settings-window-title = rox - Configurações de { $panel }
panel-save-as-preset = Salvar como predefinição
panel-save-preset-window-title = rox - Salvar { $panel } como predefinição
panel-rename = Renomear
panel-rename-name = Nome
panel-rename-note = Aparece na aba do painel e acima dele em um grupo com Mostrar títulos ligado. Vazio volta ao nome original
panel-rename-hint-after = para renomear
panel-rename-window-title = rox - Renomear { $panel }
shader-confirm-hash = Hash { $hash }
shader-confirm-arrived = Este shader chegou dentro de um layout ou de um espaço de trabalho. Ele não roda até você ler e aprovar nesta máquina.
signal-routes-none = Nada roteado: cada slot lê zero até uma rota levar um sinal a ele. Um shader pode nomear seus slots com comentários `// @slot 0: bass`, e os nomes aparecem aqui.
signal-routes-full = Todos os dezesseis slots estão roteados. Aponte um para outro lugar ou apague-o para adicionar outro.
panel-was-closed = O painel foi fechado
panel-frame-rate = { $fps } fps
panel-max-fps = Taxa de quadros máxima
    .description = O máximo de quadros por segundo que este visual desenha. Quando o limite do aplicativo é menor, vale ele
pace-note-app = Mantido em { $fps } fps por Taxa de quadros máxima em Configurações > Aparência > Visuais.
pace-note-background = Cai para { $fps } fps enquanto o rox está em segundo plano.
pace-note-scale = Desenhado abaixo da resolução { $scale }x desta tela. Alta densidade (HiDPI) em Configurações > Aparência > Visuais desenha em resolução total.
pace-held-panel = mantido em { $fps } por este painel
pace-held-app = mantido em { $fps } pelo aplicativo
pace-held-background = mantido em { $fps } em segundo plano
menubar-lowered-tip = Os visuais estão a { $fps } fps enquanto o rox está em segundo plano
settings-appearance-section-visuals = Visuais
settings-visuals-max-fps = Taxa de quadros máxima
    .description = O máximo de quadros por segundo que Milkdrop, os renderizadores, os shaders e os visualizadores embutidos desenham. Desligado segue a tela. O máximo próprio de um visual pode ficar abaixo disso, nunca acima
settings-visuals-background = Reduzir em segundo plano
    .description = Os visuais caem para esta taxa enquanto nenhuma janela do rox está ativa. Um painel destacado ou a janela de configurações em primeiro plano conta como rox
settings-visuals-high-dpi = Alta densidade (HiDPI)
    .description = Milkdrop e os renderizadores desenham na resolução total da tela. Desligado, uma tela acima de 1x recebe um pixel por pixel lógico, ampliado para caber, com a escala de renderização por cima. Os shaders sempre desenham em resolução total
settings-visuals-now-free = Os visuais desenham na taxa da tela.
settings-visuals-now-max = Os visuais desenham a no máximo { $fps } fps.
settings-visuals-now-background = Enquanto o rox está em segundo plano, os visuais desenham a no máximo { $fps } fps.
settings-visuals-now-dense = Esta tela está em { $scale }x. Milkdrop e os renderizadores desenham em 1x e ampliam.
settings-visuals-now-full = Esta tela está em { $scale }x. Milkdrop e os renderizadores desenham na sua resolução total.
panel-reset = Redefinir
panel-inverse = Inverter
panel-apply-song-theme = Aplicar tema da música
panel-page-appearance = Aparência
panel-page-behavior = Comportamento
panel-page-shader = Shader
panel-section-placement = Posicionamento
panel-section-size = Tamanho
panel-section-opacity = Opacidade
panel-section-frame = Moldura
panel-section-colors = Cores
panel-colors-overrides-note = As substituições recolorem só este painel e ficam paradas sob o tema da música; um vínculo segue outra cor do app e muda com o tema. Redefina uma amostra para voltar a seguir a paleta do app
panel-section-font = Fonte
panel-section-slider = Barra
panel-section-shader = Shader
panel-section-signals = Sinais
panel-section-slots = Slots
panel-awaiting-approval = Aguardando aprovação
panel-size-off = Desligado
panel-locked = Travado
    .description = Fixar o painel no lugar; ele não pode ser arrastado nem reorganizado no dock
panel-drag-anchor = Âncora de arraste
    .description = Arrastar em qualquer ponto do painel move a janela, enquanto os cliques simples continuam caindo nos controles dele; para layouts sem decoração de janela
panel-slot-controls = Controles de slot
    .description = Mostrar os botões de canto para trocar e remover os painéis que este hospeda. Ocultos, o layout ainda é editado pela árvore na página Layout das Configurações
panel-min-width = Largura mínima
    .description = Onde um redimensionamento para de espremer o painel. Vale como está escrito, inclusive abaixo do piso do próprio painel, então uma tira compacta pode ficar mais estreita que o padrão; vazio deixa o piso em paz
panel-max-width = Largura máxima
    .description = Limitar a largura do painel para que ele não estique quando a janela alarga
panel-min-height = Altura mínima
    .description = Onde um redimensionamento para de encurtar o painel. Vale como está escrito, inclusive abaixo do piso do próprio painel, então uma tira compacta pode ficar mais apertada que o padrão; vazio deixa o piso em paz
panel-max-height = Altura máxima
    .description = Limitar a altura do painel para que ele não estique quando a janela cresce
panel-section-send = Envio
panel-send = Enviar para o { $system }
panel-send-description = Mostra este painel com fundo transparente em outro programa deste computador, como o OBS. Continua enviando com o rox minimizado, coberto ou atrás de outra aba. Só este computador lembra da opção, então um espaço de trabalho compartilhado nunca envia
panel-send-starting = Iniciando
panel-send-live = Enviando como "{ $name }" pelo { $system }
panel-send-renamed = Enviando como "{ $name }": outro programa já envia como "{ $wanted }"
panel-send-name = Nome do remetente
panel-send-name-description = O nome com que outros programas o listam no { $system }
panel-send-width = Largura
panel-send-size-description = O tamanho da imagem em pixels. Começa no tamanho que o painel tem no rox
panel-send-height = Altura
panel-send-scale = Escala
panel-send-scale-description = De 100 a 400 por cento. O texto e tudo que depende dele crescem dentro da mesma imagem, para que uma letra enviada em 1920 por 1080 não fique minúscula
panel-send-too-large = Parado: { $width } por { $height } pixels passa do limite de { $max } por lado
panel-send-name-taken = Parado: outros programas ocupam este nome e os 99 seguintes
panel-send-device-lost = Parado: o dispositivo gráfico foi perdido. Desligue e ligue o envio de novo para reiniciar
panel-send-no-texture = Parado: o rox não conseguiu criar a imagem a enviar
panel-send-failed = Parado: { $error }
panel-own-opacity = Opacidade própria da superfície
    .description = Dar a este painel uma opacidade própria sobre o fundo, em vez da do aplicativo
panel-surface-opacity = Opacidade da superfície
panel-edge-fade = Esmaecer as bordas de rolagem
    .description = Esmaece a borda de uma lista ou grade onde há mais para rolar
panel-edge-fade-size = Comprimento do esmaecimento
    .description = Até onde o esmaecimento avança a partir da borda. Numa lista curta, no máximo cerca de um terço da altura
panel-edge-fade-style = Estilo do esmaecimento
    .description = Sobreposição pinta a cor do painel sobre a borda. Itens esmaece cada linha e bloco, o que deixa livre o fundo de um painel translúcido. Automático usa Itens em um painel translúcido
panel-edge-fade-style-auto = Automático
panel-edge-fade-style-overlay = Sobreposição
panel-edge-fade-style-items = Itens
panel-text-shadow = Sombra do texto
    .description = Coloca uma sombra suave sob o texto deste painel, para que se leia sobre um fundo agitado
panel-shadow-strength = Força da sombra
    .description = O quão escura é a sombra: baixa para um véu leve, alta para manter o texto claro legível sobre uma imagem clara
panel-shadow-color = Cor da sombra
    .description = A cor da sombra: o fundo do painel, preto ou uma que você escolher
panel-shadow-background = Fundo
panel-shadow-black = Preto
panel-shadow-custom-color = Cor personalizada
    .description = A cor da sombra quando a cor da sombra é Personalizado
panel-margin = Margem
    .description = Recuar o painel dentro da célula dele, com o fundo aparecendo pela fresta
panel-padding = Espaçamento interno
    .description = Espaço dentro da borda do painel, mantido no fundo dele mesmo
panel-rounding = Arredondamento
    .description = Arredondar os cantos do painel para dentro do fundo
panel-border = Borda
    .description = Uma linha em volta do painel, na cor definida para a Borda; um lado em zero não desenha nada
panel-font = Fonte
    .description = A tipografia do painel; o padrão segue a fonte do aplicativo
panel-font-size = Tamanho da fonte
    .description = O tamanho do texto do painel em relação à fonte do aplicativo; as linhas escalam junto
panel-letter-case = Maiúsculas
    .description = Mostra o texto do painel em maiúsculas, exceto o que é digitado; o padrão segue o grupo em volta
panel-letter-case-default = Padrão
panel-letter-case-as-written = Como escrito
panel-letter-case-upper = Tudo em maiúsculas
panel-slider-rounding = Arredondamento da barra
    .description = Arredondar a trilha e o pino das barras deste painel; redefinir segue o espaço de trabalho
panel-slider-knob = Pino da barra
    .description = A alça das barras deste painel; redefinir segue o espaço de trabalho
panel-surface-shader = Shader de superfície
    .description = Rodar um shader WGSL sobre o corpo deste painel, abaixo do shader de tela do aplicativo
panel-run-when-idle = Executar quando ocioso
    .description = Continuar desenhando quadros enquanto o áudio está em silêncio. Desligado, o shader congela no último quadro e o painel não custa nada
panel-shader-is-scene = Este shader é uma cena, então ele cobre o corpo do painel em vez de desenhar por cima. Veio de um pacote ou de uma configuração antiga; a lista acima só oferece shaders que deixam o painel legível.

## Shader picker and saving
shader-source = Fonte
shader-pick-none = Nenhum
shader-reload = Recarregar
shader-no-pipeline-title = Shaders não rodam nesta compilação
shader-run-when-idle-description = Continua desenhando enquanto o áudio está em silêncio. Desligado, o shader congela no último quadro e não usa tempo de GPU
library-busy-loading = Carregando a biblioteca
library-busy-scanning = Varrendo
library-busy-removing = Removendo
library-busy-refreshing = Atualizando
library-busy-syncing = Sincronizando
library-busy-stopping = Parando
library-busy-clearing-vectors = Limpando vetores
library-busy-clearing-tempos = Limpando tempos
library-busy-clearing-listens = Limpando reproduções
library-busy-scanning-progress = Varrendo { $done }/{ $total }
shader-no-pipeline-note = O backend gráfico desta compilação não tem pipeline de shaders, então os shaders não podem rodar.
shader-unapproved-post = Este shader chegou com um espaço de trabalho e não foi aprovado nesta máquina
shader-edit-as-file = Editar como arquivo
shader-make-private-copy = Fazer cópia privada
shader-save-replace = Substituir
shader-save-to-workspace = Salvar no espaço de trabalho
shader-save-replaces = Substitui o shader que este espaço de trabalho já chama de { $name }. Todo painel que usa esse nome muda junto
shader-save-adds = Adiciona aos shaders deste espaço de trabalho sob { $name }. Qualquer painel pode usar, e editar atualiza todos
shader-group-examples = Exemplos
shader-group-this-workspace = Este espaço de trabalho
shader-group-scenes = Cenas
shader-group-workspace-scenes = Cenas do espaço de trabalho
shader-group-overlays = Overlays
shader-group-workspace-overlays = Overlays do espaço de trabalho

## Saving a panel preset
preset-save = Salvar predefinição
preset-save-name = Nome da predefinição
preset-save-replaces = Substitui a predefinição que este espaço de trabalho já chama de { $name }
preset-save-hint-after = para salvar
preset-back-from = Traga de volta por
preset-back-add-panel = Adicionar painel
preset-back-then = depois
preset-back-presets = Predefinições
preset-back-tail = em qualquer menu de painel. As predefinições pertencem só a este espaço de trabalho; outro não vai tê-las.
preset-back-tail-global = em qualquer menu de painel. Predefinições globais aparecem em todos os espaços de trabalho.
preset-group-builtin = Incluídas
preset-group-global = Globais
preset-group-workspace = Este espaço de trabalho
preset-group-other = De { $workspace }
preset-none-for-kind = Nenhuma predefinição para este painel ainda
preset-reset = Desfazer alterações
preset-save-scope = Salvar em
    .description = Predefinições globais aparecem em todos os espaços de trabalho e levam seus shaders junto
preset-scope-workspace = Este espaço de trabalho
preset-scope-global = Global
preset-save-replaces-global = Substitui a predefinição global que já se chama { $name }

## Keyboard hints
hint-press = Pressione
hint-key-enter = Enter
hint-to-save = para salvar
hint-to-apply = para aplicar
hint-to-convert = para converter
hint-to-repair = para reparar

## Dialog buttons

# The commit and scan buttons the small editor windows share.
dialog-save = Salvar
dialog-apply = Aplicar
dialog-scan = Varrer
dialog-rescan = Reescanear

# Asked when a window with unsaved changes closes.
unsaved-title = Alterações não salvas
unsaved-body = Se você fechar esta janela agora, as alterações feitas nela serão perdidas.
unsaved-discard = Descartar

## Settings: language
settings-language = Idioma
    .description = O idioma da interface. Sistema compara com a lista do sistema operacional e cai no inglês quando nada bate
    .keywords = idioma traducao localizacao lingua importar ftl
settings-language-system = (Idioma do sistema)
settings-language-search = Buscar idiomas
settings-language-imported = { $name } (importado)
settings-language-missing = { $language } (não disponível)
settings-language-import = Importar um idioma...
settings-language-get = Obter idiomas
settings-language-imported-title = Idiomas importados
settings-language-count = { $done } de { $total } textos traduzidos
settings-language-added = { $name } adicionado
settings-language-added-part = { $done } de { $total } textos estão traduzidos. O resto está em inglês.
settings-language-left-out = { $count ->
    [one] { $count } texto do arquivo não pode ser usado.
   *[other] { $count } textos do arquivo não podem ser usados.
}
settings-language-left-out-first = Linha { $line }, { $key }: { $reason }
settings-language-skipped = Não foi possível carregar { $file }
settings-language-remove-body = A cópia que o rox guarda é excluída. O arquivo importado fica onde está.
settings-language-remove-failed = Não foi possível remover { $file }: { $reason }
settings-language-too-large = O arquivo tem mais de { $mib } MB
settings-language-not-text = O arquivo não é texto UTF-8
settings-language-character = A linha { $line } contém um caractere que não pode ser mostrado
settings-language-syntax = Não foi possível ler a linha { $line }: { $reason }
settings-language-deep = A linha { $line } tem partes demais uma dentro da outra
settings-language-no-code = O arquivo não diz em que idioma está. Adicione uma mensagem language-code a ele, ou dê a ele o código do idioma como nome, por exemplo sv.ftl.
settings-language-bad-code = "{ $code }" não é um código de idioma. Deveria ser como sv ou pt-BR.
settings-language-nothing = O arquivo não tem nenhum dos textos que o rox usa
settings-language-why-variable = o rox não tem um valor para { $name } neste texto
settings-language-why-reference = ele se refere a { $name }, que não está no arquivo
settings-language-why-loop = ele se refere a si mesmo
settings-language-why-long = ele é longo demais
settings-language-why-function = ele usa a função { $name }, e o rox não tem nenhuma
settings-language-why-character = ele contém um caractere que não pode ser mostrado
settings-language-why-number = ele contém um número longo demais
settings-language-why-twice = ele aparece duas vezes no arquivo
picker-no-matches = Nenhum resultado
command-palette-recent = Recentes
command-palette-unavailable = Indisponível agora
command-palette-change-shortcut = Mudar o atalho
command-palette-hint = Enter para executar, clique direito para mudar o atalho
command-palette-hint-step = Enter para escolher, Backspace para voltar
picker-icon-none = Nenhum
picker-icon-search = Buscar ícones
picker-font-default = Padrão
picker-font-search = Buscar fontes
settings-search-no-matches = Nada corresponde a "{ $text }"
settings-search-scope = Buscar apenas na página aberta

## Embed dialog
bookmark-new-title = Novo marcador
bookmark-edit-title = Editar marcador
bookmark-window-title = rox - { $verb }
bookmark-name = Nome
bookmark-name-placeholder = Opcional, sem nome o horário aparece no lugar
bookmark-position = Em { $time }
bookmark-color = Cor
bookmark-color-accent = Destaque do tema
bookmark-color-custom = Personalizada...
bookmark-color-red = Vermelho
bookmark-color-orange = Laranja
bookmark-color-yellow = Amarelo
bookmark-color-green = Verde
bookmark-color-teal = Turquesa
bookmark-color-blue = Azul
bookmark-color-purple = Roxo
bookmark-color-pink = Rosa
bookmark-save = Salvar
bookmark-hint-before = Pressione
bookmark-hint-key = Enter
bookmark-hint-after = para salvar
bookmark-menu-play = Tocar a partir daqui
bookmark-menu-rename = Renomear...
bookmark-menu-color = Cor
bookmark-menu-move = Mover para a posição atual
bookmark-menu-remove = Remover
bookmark-menu-remove-many = Remover { $count } marcadores
bookmarks-remove-title = { $count ->
    [one] Remover 1 marcador?
   *[other] Remover { $count } marcadores?
}
bookmarks-remove-body = { $count ->
    [one] O marcador some e a faixa dele fica na biblioteca.
   *[other] Os marcadores somem e as faixas deles ficam na biblioteca.
}
bookmarks-title = Marcadores
bookmarks-empty = Nenhum marcador ainda. Pressione M enquanto uma faixa toca para criar um, ou Shift+M para dar um nome.
cue-menu-insert = Inserir ponto aqui
cue-menu-bookmark = Adicionar marcador aqui
cue-menu-remove = Remover ponto
position-bound-streaming = Indisponível durante a transmissão
bake-window-title = rox - Incorporar metadados salvos
bake-title = Incorporar metadados salvos
bake-intro = Escreve os metadados salvos nos próprios arquivos, para que outro player também os leia. Nada é recalculado.
bake-formats = Só MP3, FLAC, Opus, WavPack, Monkey's Audio e Musepack; outros formatos e faixas de CUE são pulados
bake-source-lyrics = Letras
bake-source-gain = ReplayGain
bake-source-acoustic = Descrições acústicas
bake-source-tempo = Andamento
bake-detail-nothing = nada salvo para incorporar
bake-detail-only-skipped = nada a escrever, { $skipped } a pular
bake-detail-writes = { $count ->
    [one] { $count } arquivo a escrever
   *[other] { $count } arquivos a escrever
}
bake-detail-writes-skipped = { $count ->
    [one] { $count } arquivo a escrever, { $skipped } a pular
   *[other] { $count } arquivos a escrever, { $skipped } a pular
}
bake-error-read = Não foi possível ler a biblioteca: { $error }
bake-survey-counting = Vasculhando a biblioteca
bake-survey-progress = Lendo tags, { $done } de { $total }
bake-nothing-to-embed = Nada para incorporar: os arquivos já têm tudo que o rox guardou
bake-rewrites = { $count ->
    [one] { $count } arquivo será reescrito
   *[other] { $count } arquivos serão reescritos
}
bake-hint-before = Pressione
bake-hint-key = Enter
bake-hint-after = para incorporar
bake-embed = Incorporar
bake-cancel = Cancelar
bake-summary-files = { $count ->
    [0] { $count } arquivos
    [one] 1 arquivo
   *[other] { $count } arquivos
}
bake-summary-updated = Atualizou { $files }
bake-summary-stopped = Parou depois de atualizar { $files }
bake-summary-skipped = { $count ->
    [0] , { $count } pulados
    [one] , { $count } pulado
   *[other] , { $count } pulados
}
bake-summary-failed = , { $count } com falha

## Arrange editors and header pieces
arrange-chip-tip = Clique com o botão direito para configurar
arrange-shown = Visível
arrange-hidden = Oculto
tile-face-mosaic = Mosaico de capas
tile-face-tinted = Mosaico tingido
tile-face-gradient = Cartão gradiente
tile-face-color = Cartão de cor
head-piece-artist = Artista
head-piece-album = Álbum
head-piece-year = Ano
head-piece-original-year = Ano original
head-piece-genre = Gênero
head-piece-quality = Qualidade
head-piece-tracks = Faixas
head-piece-time = Tempo
head-piece-spacer = Espaçador
head-piece-divider = Divisor
piece-action = Ação
piece-action-on = Executa com
piece-click = Clique
piece-click-tip = Clique: { $action }
piece-double-click = Clique duplo
piece-double-click-tip = Clique duplo: { $action }
piece-middle-click = Clique do meio
piece-middle-click-tip = Clique do meio: { $action }
piece-length-stretch = Esticado
piece-length-small = Pequeno
piece-length-medium = Médio
piece-length-large = Grande
piece-length-bar = Barra
head-piece-art = Capa
head-unknown = Desconhecido
status-item-count = Contagem
status-item-time = Tempo
status-item-albums = Álbuns
status-item-artists = Artistas
status-item-plays = Reproduções
volume-item-icon = Ícone
volume-item-slider = Barra
volume-item-percent = Porcentagem

## Filter chips and search menus
filter-field-artist = Artista
filter-field-album-artist = Artista do álbum
filter-field-album = Álbum
filter-field-genre = Gênero
filter-field-source = Fonte
filter-field-year = Ano
filter-field-folder = Pasta
filter-field-comment = Comentário
filter-unknown = Desconhecido
filter-clear = Limpar
query-show-search-box = Mostrar campo de busca
query-own-query = Busca própria
query-shared-query = Busca compartilhada
headers-off = Desligado
headers-compact = Compacto
headers-expanded = Expandido

## Panel context menu
panel-dock-back = Reacoplar
panel-pop-out = Destacar
panel-close = Fechar
panel-reopen-nearby = { $panel } voltou, o mais perto do lugar antigo que o layout ainda permite
panel-reopen-home = O lugar antigo de { $panel } não existe mais, então ele voltou para o layout principal
panel-duplicate = Duplicar
panel-reveal-in-browser = Mostrar no gerenciador de arquivos
panel-move-to-trash = Mover para a lixeira...
panel-play-next = Tocar em seguida
panel-add-to-queue = Adicionar à fila
panel-add-to-playlist = Adicionar à playlist
panel-filter-album = Filtrar por álbum
panel-filter-artist = Filtrar por artista
panel-show-album = Mostrar álbum
panel-show-artist = Mostrar artista
panel-show-genre = Mostrar gênero
panel-remove-bookmarks = { $count ->
    [one] Remover marcador
   *[other] Remover { $count } marcadores
}
panel-favourite-add = Adicionar aos favoritos
panel-favourite-remove = Remover dos favoritos
panel-copy = Copiar
panel-copy-title = Copiar título
panel-copy-artist = Copiar artista
panel-copy-album = Copiar álbum
panel-copy-artist-album = Copiar artista e álbum
panel-copy-artist-title = Copiar artista e título
panel-copy-filename = Copiar nome do arquivo
panel-copy-path = Copiar caminho
panel-copy-link = Copiar link
panel-open-in-browser = Abrir no navegador
panel-link-missing = Não tem página na web
panel-link-failed = Não foi possível obter o link
plugin-action-run = Executar
plugin-action-options-waiting = Perguntando ao plugin
plugin-action-options-none = Nada para escolher
plugin-action-done = { $action } concluído
plugin-action-failed = { $action } falhou
plugin-action-stopped = { $action } interrompido
plugin-action-show-in-folder = Mostrar na pasta
plugin-action-open-link = Abrir link
plugin-action-by-client = { $action }, executada por um cliente MCP
shader-pick-missing = { $name } (ausente)
shader-pick-custom = Personalizado

## Shipped shader examples
shader-blurb-plasma = Cor à deriva tirada só dos seus uniforms, então custa um quad simples.
shader-blurb-trails = Borra o próprio quadro anterior, então roda no passe de tela.
shader-blurb-sheen = Uma vinheta e um brilho que passeia, overlay transparente para um painel que já desenha.
shader-blurb-shadow = Uma sombra projetada pelo próprio texto e pelos controles do painel, lida da captura da máscara.
shader-blurb-cover = A capa da faixa que está tocando, em letterbox sobre um banho da própria cor dela.
shader-blurb-badge = A capa como um cartãozinho parado num canto, com um slot para movê-la de lugar.
shader-blurb-lamp = Uma luz que segue o cursor e responde a cliques, overlay transparente.
shader-blurb-cube = Um cubo em wireframe cambaleando num 3D falso, desenhado como luz aditiva.
shader-blurb-bloom = Orbes à deriva com bloom por um segundo passe pela metade do tamanho, a cadeia em miniatura.
shader-blurb-tube = Reproduz o painel abaixo através de uma tela curva de CRT, scanlines e tudo.

## Go-to modal

goto-placeholder = 1:23, 83 ou 1:02:03
goto-nothing-playing = Nada está tocando
goto-target = Ir para { $time }
goto-unreadable = Não é um tempo
goto-hint-before = Pressione
goto-hint-key = Enter
goto-hint-after = para ir

## Transport strip pieces
seek-item-elapsed = Decorrido
seek-item-strip = Barra
seek-item-ending = Restante
seek-item-duration = Duração
info-item-track-no = Nº da faixa
info-item-title = Título
info-item-duration = Duração
info-item-next = Próxima
info-item-queued = Na fila
info-item-artist-scrobbles = Scrobbles do artista
info-item-track-scrobbles = Scrobbles da faixa
info-item-output = Saída
info-item-favourite = Favorito
info-item-rating = Avaliação
playback-item-previous = Anterior
playback-item-seek-back = Retroceder
playback-item-play = Reproduzir
playback-item-seek-forward = Avançar
playback-item-next = Próxima
playback-item-stop = Parar
playback-item-volume = Volume
playback-item-loop = Repetir
playback-item-shuffle = Embaralhar
playback-item-continue = Continuar
playback-item-crossfade = Crossfade
playback-item-speed = Velocidade
playback-item-random = Aleatório
playback-item-stop-after = Parar depois
playback-item-ab-repeat = Repetir A-B
playback-item-favourite = Favorito
playback-item-rating = Avaliação
playback-sleep-15 = Parar depois de 15 minutos
playback-sleep-30 = Parar depois de 30 minutos
playback-sleep-60 = Parar depois de uma hora
playback-sleep-90 = Parar depois de 90 minutos
playback-sleep-off = Sem temporizador
playback-sleep-off-remaining = Cancelar o temporizador (faltam { $minutes } min)
playback-sleep-tip = Temporizador de sono
playback-sleep-tip-remaining = Temporizador, faltam { $minutes } min
menubar-button-tasks = Botão de tarefas
menubar-button-sleep = Botão do temporizador
menubar-button-rescan = Botão de reescanear
menubar-rescan-tip = Reescanear as pastas da biblioteca
menubar-stop-scan-tip = Parar a varredura
menubar-design-mode-tip = Modo de design: adicionar, organizar e remover painéis

# The menubar's line after a scan: the track count, then what changed.
library-status-with-details = { $tracks } ({ $details })
library-status-joiner = { ", " }
library-status-indexed = { $count } indexadas
library-status-unchanged = { $count } sem mudanças
library-status-untagged = { $count } sem tags
library-status-removed = { $count } removidas
library-status-unreachable = { $count ->
    [one] { $count } pasta inacessível
   *[other] { $count } pastas inacessíveis
}
library-status-stopped-early = parado antes do fim
library-status-updated = { $count } atualizadas
library-status-renamed = { $count } renomeadas
library-status-cleared-vectors = Vetores limpos: { $count }
library-status-cleared-tempos = Andamentos medidos limpos: { $count }
library-status-cleared-listens = Reproduções limpas: { $count }
library-error-open = Não foi possível abrir o banco de dados da biblioteca: { $reason }
library-locked-waiting = Outro programa está usando o banco de dados da biblioteca. Aguardando ele terminar...
library-locked-gave-up = Outro programa manteve o banco de dados da biblioteca ocupado. Reinicie o rox quando ele liberar.
library-error-set-aside = Não foi possível separar o banco de dados da biblioteca: { $reason }
library-damaged-title = Não é possível ler o banco de dados da biblioteca
library-damaged-body = O rox não consegue ler o banco de dados da biblioteca. Separar o arquivo, mantendo-o, e reconstruir a biblioteca a partir das suas pastas de música? Tags e avaliações salvas nos seus arquivos voltam. Contagens de reprodução, histórico, playlists, marcadores e análises guardados só no banco de dados, não.
library-damaged-yes = Separar e reconstruir
library-error-genre-merge = Não foi possível unificar "{ $source }" em "{ $target }": { $reason }
library-error-genre-unmerge = Não foi possível desfazer a unificação em "{ $target }": { $reason }
library-error-clear-vectors = Não foi possível limpar os vetores: { $reason }
library-error-clear-tempos = Não foi possível limpar os andamentos medidos: { $reason }
library-error-clear-listens = Não foi possível limpar o histórico de audição: { $reason }
library-error-link = Não foi possível vincular as faixas: { $reason }
library-error-unlink = Não foi possível desvincular as faixas: { $reason }
library-error-apart = Não foi possível atualizar as duplicatas: { $reason }
library-error-original = Não foi possível mudar a gravação original: { $reason }
library-error-record-edit = As tags foram salvas, mas a biblioteca não conseguiu registrá-las: { $reason }
library-error-record-rename = Os arquivos foram renomeados, mas a biblioteca não conseguiu registrar os novos nomes: { $reason }
library-error-rate = Não foi possível salvar a avaliação na biblioteca: { $reason }
library-error-load = Não foi possível ler a biblioteca: { $reason }
library-error-favourite = { $count ->
    [one] Não foi possível salvar o favorito: { $reason }
   *[other] Não foi possível salvar os favoritos: { $reason }
}
library-error-bookmark-save = Não foi possível salvar o marcador: { $reason }
library-error-bookmark-remove = { $count ->
    [one] Não foi possível remover o marcador: { $reason }
   *[other] Não foi possível remover os marcadores: { $reason }
}
library-error-playlist-create = Não foi possível criar "{ $name }": { $reason }
library-error-playlist-rename = Não foi possível renomear a playlist para "{ $name }": { $reason }
library-error-playlist-rules = Não foi possível salvar as regras da playlist: { $reason }
library-error-playlist-delete = Não foi possível excluir a playlist: { $reason }
library-error-playlist-add = { $count ->
    [one] Não foi possível adicionar 1 faixa a "{ $name }": { $reason }
   *[other] Não foi possível adicionar { $count } faixas a "{ $name }": { $reason }
}
library-error-playlist-add-unnamed = { $count ->
    [one] Não foi possível adicionar 1 faixa à playlist: { $reason }
   *[other] Não foi possível adicionar { $count } faixas à playlist: { $reason }
}
library-error-playlist-place = As faixas foram adicionadas a "{ $name }", mas não onde foram soltas: { $reason }
library-error-playlist-place-unnamed = As faixas foram adicionadas, mas não onde foram soltas: { $reason }
library-error-playlist-move = Não foi possível mover as faixas na playlist: { $reason }
library-error-playlist-remove = { $count ->
    [one] Não foi possível tirar a faixa da playlist: { $reason }
   *[other] Não foi possível tirar { $count } faixas da playlist: { $reason }
}
library-error-playlist-import = Não foi possível importar "{ $name }": { $reason }
library-error-playlist-undo = Não foi possível desfazer a alteração na playlist: { $reason }
library-error-playlist-redo = Não foi possível refazer a alteração na playlist: { $reason }
library-error-playlist-folder-create = Não foi possível criar a pasta "{ $name }": { $reason }
library-error-playlist-folder-rename = Não foi possível renomear a pasta para "{ $name }": { $reason }
library-error-playlist-folder-delete = Não foi possível excluir a pasta: { $reason }
library-error-playlist-folder-file = Não foi possível mover para a pasta: { $reason }
library-error-station-save = { $count ->
    [one] Não foi possível salvar a estação: { $reason }
   *[other] Não foi possível salvar { $count } estações: { $reason }
}
library-error-station-remove = { $count ->
    [one] Não foi possível remover a estação: { $reason }
   *[other] Não foi possível remover { $count } estações: { $reason }
}
library-reason-disk-full = o disco está cheio
library-reason-read-only = não é possível gravar na pasta da biblioteca
library-reason-damaged = o arquivo da biblioteca está danificado
library-reason-busy = a biblioteca estava ocupada
library-error-repeated = { $line } ({ $count ->
    [one] { $count } vez
   *[other] { $count } vezes
})
player-error-device-lost = saída de áudio: dispositivo perdido
player-error-output = saída de áudio: { $reason }
player-error-output-stuck = A saída de áudio não respondeu em { $secs } s. Verifique o dispositivo de som e inicie a reprodução de novo.
sources-error-no-server = nenhum servidor configurado
sources-error-sync-running = já há uma sincronização em andamento
lastfm-auth-needs-key = informe primeiro uma chave de API e um segredo
plugin-radio-empty = o rádio voltou vazio
job-nothing-to-measure = não sobrou nada para medir
job-nothing-decodable = nada decodificável
job-nothing-to-romanize = não sobrou nada para romanizar
discord-unknown-track = Faixa desconhecida
discord-unknown-artist = Artista desconhecido
discord-button-lastfm = Ver no Last.fm
discord-button-youtube = Buscar no YouTube
settings-library-acoustic-extractor-installed = O embutido não precisa de download e descreve timbre e ritmo. { $model } ouve mais, e é o modelo que a página Modelos de ML oferece. Trocar descreve a biblioteca de novo com o novo
settings-library-acoustic-extractor-none = O embutido não precisa de download e descreve timbre e ritmo. Nenhum modelo está instalado, então ainda não há para o que trocar: baixe { $model }, ou escolha um arquivo de pesos seu, na página Modelos de ML
settings-library-watch-over-limit = Desligado: esta biblioteca abrange { $dirs } pastas e cada uma precisa de um monitor de arquivos do Linux, mais do que os { $limit } que o app pega do orçamento compartilhado do sistema. Reescaneie à mão para trazer as mudanças
settings-storage-vectors-known = { $model }, { $dim } valores por faixa. Limpar devolve o espaço, e ter as descrições de novo exige uma passada inteira pela biblioteca
settings-storage-vectors-orphaned = { $dim } valores por faixa, de um modelo que o rox não grava. Limpar não perde nada.
settings-mlmodels-custom-description = { $path }. { $dim } valores por faixa, guardados sob { $id }, para que seus vetores nunca se misturem com os do catálogo

## Custom button states

button-state-playback = Reprodução
button-state-playback-playing = Tocando
button-state-playback-paused = Pausado
button-state-repeat = Repetir
button-state-repeat-off = Desligado
button-state-repeat-all = Fila
button-state-repeat-one = Faixa
button-state-shuffle = Ordem do embaralhamento
button-state-shuffle-random = Aleatória
button-state-shuffle-similar = Similar
button-state-shuffle-albums = Álbuns
button-state-keep-groupings = Manter agrupamentos juntos
button-state-keep-groupings-off = Desligado
button-state-keep-groupings-on = Ligado
button-state-shuffling = Embaralhar
button-state-shuffling-on = Ligado
button-state-shuffling-off = Desligado
button-state-mute = Mudo
button-state-mute-muted = Sem som
button-state-mute-unmuted = Com som
button-state-stop-after = Parar depois da faixa
button-state-stop-after-armed = Armado
button-state-stop-after-off = Desligado
button-state-ab-repeat = Repetir A-B
button-state-ab-repeat-off = Sem marcas
button-state-ab-repeat-a-set = A marcado
button-state-ab-repeat-looping = Repetindo
button-state-continuation = Continuar tocando
button-state-continuation-off = Desligado
button-state-continuation-continue = Descendo a lista
button-state-continuation-weighted = Nunca tocadas primeiro
button-state-stop = Parar
button-state-stop-active = Algo carregado
button-state-stop-idle = Nada carregado
button-state-crossfade = Crossfade
button-state-crossfade-off = Desligado
button-state-crossfade-on = Ligado
button-state-crossfade-albums = Crossfade dentro dos álbuns
button-state-crossfade-albums-off = Desligado
button-state-crossfade-albums-on = Ligado
button-state-speed = Velocidade
button-state-speed-normal = Normal
button-state-speed-changed = Alterada
button-state-speed-at = Velocidade escolhida
button-state-speed-at-inactive = Desligada
button-state-speed-at-active = Ligada
button-state-keep-pitch = Manter o tom
button-state-keep-pitch-off = Desligado
button-state-keep-pitch-on = Ligado
button-state-pitch = Tom
button-state-pitch-normal = Normal
button-state-pitch-changed = Alterado
button-state-sleep = Temporizador de sono
button-state-sleep-armed = Armado
button-state-sleep-off = Desligado
button-state-eq = Equalizador
button-state-eq-on = Ligado
button-state-eq-off = Desligado
button-state-exclusive-output = Saída exclusiva
button-state-exclusive-output-on = Ligado
button-state-exclusive-output-off = Desligado
button-state-replaygain = ReplayGain
button-state-replaygain-off = Desligado
button-state-replaygain-track = Faixa
button-state-replaygain-album = Álbum

button-state-theme = Tema
button-state-theme-dark = Escuro
button-state-theme-light = Claro
button-state-design-mode = Modo de design
button-state-design-mode-on = Ligado
button-state-design-mode-off = Desligado
button-state-resize-lock = Trava do redimensionamento
button-state-resize-lock-locked = Travado
button-state-resize-lock-unlocked = Destravado
button-state-menubar = Barra de menus
button-state-menubar-shown = Visível
button-state-menubar-hidden = Oculta
button-state-decorations = Decorações do sistema
button-state-decorations-on = Ligado
button-state-decorations-off = Desligado
button-state-art-theming = Tema da música
button-state-art-theming-on = Ligado
button-state-art-theming-off = Desligado
button-state-quit-to-tray = Continuar na bandeja
button-state-quit-to-tray-on = Ligado
button-state-quit-to-tray-off = Desligado
button-state-double-size = Tamanho duplo
button-state-double-size-on = Ligado
button-state-double-size-off = Desligado
button-state-seams = Costuras dos painéis
button-state-seams-on = Ligado
button-state-seams-off = Desligado
button-state-readings = Leituras dos nomes
button-state-readings-on = Ligado
button-state-readings-off = Desligado
button-state-scrobbling = Scrobbling
button-state-scrobbling-on = Ligado
button-state-scrobbling-off = Desligado
button-state-discord = Presença no Discord
button-state-discord-on = Ligado
button-state-discord-off = Desligado
button-state-broadcast = Transmissão Icecast
button-state-broadcast-on = Ligado
button-state-broadcast-off = Desligado
button-state-capture = Captura de músicas
button-state-capture-on = Ligado
button-state-capture-off = Desligado
button-state-favourite = Favorito
button-state-favourite-on = Favorito
button-state-favourite-half = Favorito de um lado só
button-state-favourite-off = Não é favorito
button-state-favourite-none = Nada para marcar
button-state-mini = Layout mini
button-state-mini-mini = Mini
button-state-mini-primary = Principal
button-state-layout = Layout
button-state-layout-inactive = Não exibido
button-state-layout-active = Exibido
button-state-layout-missing = Ausente
button-state-view = Visão/aba
button-state-view-inactive = Não exibida
button-state-view-active = Exibida
button-state-watch-folders = Monitorar pastas
button-state-watch-folders-on = Ligado
button-state-watch-folders-off = Desligado
button-state-post-shader = Shader de overlay
button-state-post-shader-on = Ligado
button-state-post-shader-off = Desligado
button-state-backdrop-shader = Shader de fundo
button-state-backdrop-shader-on = Ligado
button-state-backdrop-shader-off = Desligado
button-state-backdrop-all-windows = Fundo em todas as janelas
button-state-backdrop-all-windows-on = Ligado
button-state-backdrop-all-windows-off = Desligado
button-state-milkdrop-backdrop = Fundo Milkdrop
button-state-milkdrop-backdrop-on = Ligado
button-state-milkdrop-backdrop-off = Desligado
button-state-milkdrop-hard-cuts = Cortes secos do Milkdrop
button-state-milkdrop-hard-cuts-on = Ligado
button-state-milkdrop-hard-cuts-off = Desligado
button-state-milkdrop-lock = Trava do preset do Milkdrop
button-state-milkdrop-lock-locked = Travado
button-state-milkdrop-lock-unlocked = Destravado

## Custom controls panel

# The panel of user-built buttons: its name in the catalog and on its tab,
# and the placeholder a button with no command wears.
panel-catalog-custom-controls = Controles personalizados
panel-title-custom-controls = Controles personalizados
panel-controls-unconfigured = Ainda não configurado

## Custom button editor

# The panel's settings page: the button list, what each button does, the
# state it follows, and the look it wears in each case of that state.
button-editor-section-buttons = Botões
button-editor-section-layout = Layout
    .description = Os botões da faixa, em ordem. Todo botão começa na bandeja abaixo, e arrastar um de volta para baixo tira ele da faixa sem apagar.
button-editor-add = Adicionar botão
button-editor-empty = Nenhum botão ainda. Adicione um e escolha o que ele faz.
button-editor-unnamed = Sem comando
button-editor-action = Comando
    .description = O que um clique neste botão faz.
button-editor-action-none = Escolha um comando
button-editor-action-search = Buscar comandos
button-editor-action-empty = Nenhum resultado
button-editor-layout = Layout
    .description = O layout para o qual um clique troca. Um clique enquanto ele aparece volta ao layout principal.
button-editor-layout-none = Escolha um layout
button-layout-leave = Sair de { $name }
button-layout-missing = Este espaço de trabalho não tem um layout chamado { $name }
button-layout-unset = Nenhum layout escolhido ainda
controls-show-as = Mostrar como
    .description = Uma fileira de ícones ou uma lista com um nome e um estado em cada linha
controls-show-as-list = Lista
controls-show-as-row = Fileira
controls-slider-speed = Barra de velocidade
controls-slider-pitch = Barra de tom
controls-slider-volume = Barra de volume
button-editor-view = Visão/aba
    .description = O que um clique mostra. Primeiro vem uma visão da Navegação com esse nome, depois um painel em uma aba, gaveta, popover ou slide.
button-editor-view-none = Escolha uma visão ou aba
button-editor-jump-view-description = A visão ou aba a mostrar antes do pulo, para que a faixa tocando apareça nela. Sem ela, todas as listas da janela pulam e nada mais muda.
button-editor-jump-view-none = Manter a visão atual
button-view-missing = Nada nesta janela se chama { $name }
button-editor-speed = Velocidade
    .description = A velocidade em que toca depois de um clique.
button-editor-speed-none = Escolha uma velocidade
button-editor-plugin-action = Ação de plugin
    .description = Qual ação de plugin um clique executa. Uma ação de faixa vale para a faixa que está tocando
button-editor-plugin-action-none = Escolha uma ação
plugin-button-label = { $plugin }: { $action }
plugin-button-missing = Nenhum plugin em execução oferece { $name }
plugin-button-needs-track = { $action } precisa de uma faixa do plugin tocando
button-editor-state = Segue
    .description = O estado do player que o ícone, a cor e o tooltip deste botão acompanham.
button-editor-state-none = Nada
button-editor-case-always = Sempre
button-editor-preview = Prévia
button-editor-icon = Ícone
button-editor-color = Cor
button-editor-tip = Tooltip
button-editor-tip-placeholder = O que aparece ao passar o ponteiro

## Dock chrome
dock-empty-tab = Aba vazia
dock-unnamed = Sem nome
dock-tiles = Blocos
dock-zoom-in = Aproximar
dock-zoom-out = Afastar
dock-collapse = Recolher
dock-expand = Expandir

## Shader picker notes
shader-note-empty = Escolha um exemplo para começar, ou aponte o rox para um arquivo .wgsl com um estágio de fragmento definindo fs_user(uv)
shader-note-missing = { $name } não está mais nos shaders deste espaço de trabalho, então nada é pintado. Escolha outra coisa aqui e este painel ganha uma fonte própria.
shader-note-shared = Compartilhado por este espaço de trabalho. Editar atualiza todas as superfícies que o usam.
shader-note-file = { $path }. O que você salva é recarregado enquanto o shader desenha, e a fonte fica guardada dentro dos layouts e pacotes, então ela continua funcionando numa máquina que nunca teve o arquivo.
shader-note-custom = Esta fonte fica guardada dentro do layout ou pacote dela, sem arquivo por trás. Editar como arquivo escreve a fonte para fora e passa a acompanhar o que você salvar.

## Panel pages and shared sides
panel-page-layout = Layout
panel-page-view = Visualização
panel-page-content = Conteúdo
panel-page-source = Fonte
panel-page-bindings = Vínculos
panel-page-emitters = Emissores
panel-page-forces = Forças
panel-page-scene = Cena
side-left = Esquerda
side-right = Direita
genre-face-mosaic = Mosaico
genre-face-tinted = Tingido
genre-face-gradient = Gradiente
genre-face-color = Cor

## Library panel
panel-title-library = Biblioteca
library-play = Reproduzir
library-play-album = Reproduzir álbum
library-play-group = Reproduzir grupo
library-play-tracks = Reproduzir { $count } faixas
library-play-similar = Reproduzir similares
library-filter-by-album = Filtrar por álbum
library-filter-by-artist = Filtrar por artista
library-jump-to-playing = Ir para a faixa tocando
library-menu-display = Exibição
library-collapse-all = Recolher tudo
library-expand-all = Expandir tudo
library-disc = Disco { $number }
album-page-missing = Fora da biblioteca
album-page-no-album = Sem álbum
album-page-shuffle = Embaralhar
genre-page-years-all = Mostrar todos os anos
genre-page-years = { $from } a { $to }
genre-page-through-years = Reproduzir ao longo dos anos
genre-page-undated = { $count ->
    [one] { $count } faixa não tem ano
   *[other] { $count } faixas não têm ano
}
genre-page-more = Mostrar mais
genre-page-fewer = Mostrar menos
genre-page-related = Gêneros relacionados
genre-page-empty = Nenhuma faixa da biblioteca tem este gênero.
genre-page-queue-some = Adicionar { $count } de { $total } à fila
library-empty-title = Abra uma pasta de música
library-empty-note = Ela é escaneada para a biblioteca (flac, mp3, ogg, opus, m4a, aac, wav, aiff, wv, ape, mpc)
library-empty-found-nothing = Nenhuma música nas pastas da biblioteca. Clique para adicionar outra
library-unopened-title = Não foi possível abrir a biblioteca
library-unopened-reason = Motivo: { $reason }
library-unopened-note = Reinicie o rox para tentar de novo. O erro também está no log
library-selection-empty = Nada selecionado
library-selection-empty-note = Escolha um álbum, um artista ou um gênero para listar aqui as músicas
library-wait-loading = Carregando a biblioteca
library-wait-listing = Procurando arquivos de música
library-wait-reading = { $done } de { $total } arquivos lidos
library-wait-stopping = Parando o escaneamento
library-headers = Cabeçalhos
    .description = Cabeçalhos sobre cada grupo de faixas; uma ordenação move grupos inteiros
library-group-by = Agrupar por
    .description = Pelo que os cabeçalhos agrupam as faixas
library-header-row = Linha de cabeçalho
    .description = O que os cabeçalhos de uma linha mostram, da esquerda para a direita; um espaçador ou divisor separa os lados
library-header-lines = Linhas do cabeçalho
    .description = As linhas do bloco, de cima para baixo; uma linha vazia some
library-follow-description = Rolar até a linha que está tocando sempre que a faixa muda
library-select-description = Selecionar a linha que está tocando e rolar até ela sempre que a faixa muda. Logo depois que você rola a lista, só seleciona
library-resume-description = Rolar de volta para a linha que está tocando depois que você para de navegar
library-smooth-description = Deslizar até a linha em vez de saltar
library-columns = Colunas
    .description = Quais colunas aparecem; arraste os cabeçalhos no painel para reordenar e redimensionar
column-group-basics = Básico
column-group-sort-names = Nomes de ordenação
column-group-release = Lançamento
column-group-classical = Clássica
column-group-credits = Créditos
column-group-file = Arquivo
column-group-stats = Estatísticas
column-group-online = Online
column-group-custom = Tags personalizadas
column-group-count = { $group } ({ $on }/{ $total })
library-column-headers = Cabeçalhos de coluna
    .description = A linha de cabeçalho ordenável sobre a lista; oculta, as colunas mantêm a ordem e a largura
library-column-rename = Renomear...
library-column-rename-reset = Redefinir nome
library-column-rename-name = Cabeçalho
library-column-rename-note = Mostrado no lugar do cabeçalho embutido; vazio o traz de volta, e um único espaço deixa o cabeçalho em branco
library-column-rename-window-title = rox - Renomear { $column }
library-column-fill = Preencher a largura
library-sort-on-click = Ordenar ao clicar
    .description = Ordena clicando em qualquer ponto do cabeçalho em vez do ícone; reordenar uma coluna passa a exigir Alt e arrastar
library-group-search-results = Agrupar resultados da busca
    .description = Mantém os cabeçalhos de grupo atuais durante a busca; desative para mostrar as faixas encontradas em uma lista simples
library-compact-plays = Reproduções compactas
    .description = A coluna de reproduções como um número pequeno com um traço ao lado
source-icon = Ícone da fonte
    .description = Mostrar após o título o ícone do plugin ou servidor de onde a faixa vem. Arquivos locais ficam sem ícone
library-line-height = Altura das linhas do cabeçalho
    .description = Uma linha de cabeçalho; o bloco e a capa crescem com ela, independentes das linhas de faixa
library-text-size = Tamanho do texto
    .description = O texto das linhas de cabeçalho, independente da altura delas, para que a capa cresça sozinha
library-flush-background = Fundo rente
    .description = Colocar os cabeçalhos no fundo da lista em vez do tom elevado; o tema da música move os dois juntos
library-gap-above = Espaço acima
    .description = Recortado do topo do bloco; a lista aparece por ali, e as linhas se apertam para caber
library-gap-below = Espaço abaixo
    .description = O mesmo abaixo do bloco, antes das faixas dele
library-section-rows = Linhas
library-row-height = Altura da linha
    .description = As linhas de faixa; o texto acompanha, e os dois escalam com a fonte do aplicativo
library-row-spacing = Espaçamento entre linhas
    .description = Altura extra que cada linha ocupa; folga sem aumentar o texto
library-stripes = Destaque alternado
    .description = Tingir uma linha de faixa sim, outra não, para que uma lista longa se leia melhor
library-row-borders = Bordas de linha
    .description = O fio de cabelo abaixo de cada linha de faixa
library-art-description = A miniatura dos cabeçalhos expandidos: a capa, o retrato do artista ou a face do gênero. Ela é tão alta quanto o cabeçalho, então as linhas do cabeçalho na página Layout e a altura das linhas definem o tamanho
library-art-rounding = Arredondamento da capa
    .description = Arredondar os cantos da capa
library-art-position = Posição da capa
    .description = De que lado do bloco fica a miniatura dos cabeçalhos expandidos
library-art-margin = Margem da capa
    .description = Recuar a miniatura, que é tão alta quanto as linhas do cabeçalho; a altura das linhas as define
library-circular-portraits = Retratos circulares
    .description = Agrupado por artista, arredondar as miniaturas até o círculo completo do mural em vez de usar o controle de arredondamento
library-genre-face = Face do gênero
    .description = Agrupado por gênero, o que a miniatura mostra: as capas, as capas banhadas na cor do gênero, ou um cartão de cor sob a geometria dele
library-preset-compact = Compacto
library-preset-showcase = Vitrine
library-preset-dj = DJ
library-preset-tagging = Etiquetagem
library-preset-audiophile = Audiófilo

## Stations panel

stations-title = Estações
stations-play = Reproduzir
stations-play-count = Reproduzir { $count } estações
stations-remove = Remover
stations-remove-count = Remover { $count } estações
stations-remove-title = { $count ->
    [one] Remover 1 estação?
   *[other] Remover { $count } estações?
}
stations-remove-body = { $count ->
    [one] A estação sai da biblioteca até que a URL dela seja adicionada de novo.
   *[other] As estações saem da biblioteca até que as URLs delas sejam adicionadas de novo.
}
stations-find = Buscar estações...
stations-manage = Gerenciar estações...
stations-import = Importar estações...
stations-import-empty = Esse arquivo não tem nenhuma URL de fluxo
stations-not-a-stream = As estações tocam por http ou https; isso não é uma URL de fluxo
stations-checking = Verificando o fluxo
stations-is-hls = Isso é uma lista de segmentos HLS; o rox toca um fluxo contínuo
stations-is-a-playlist = Isso é uma lista de estações; leia com Importar estações
stations-not-audio = Essa URL responde com { $kind }, não com áudio
stations-added-unchecked = Adicionada sem verificação: o fluxo não respondeu ({ $reason })
stations-empty-title = Nenhuma estação ainda
stations-empty = Busque uma no diretório, ou mantenha sua lista nas configurações.
stations-on-air = No ar
stations-clocks = Tempo nesta música e nesta estação
stations-homepage = Abrir o site
stations-copy-url = Copiar URL do fluxo
stations-copy-url-count = Copiar { $count } URLs de fluxo

## Station directory

directory-window-title = Diretório de estações
directory-placeholder = Encontrar estações no radio-browser.info
directory-search = Buscar no diretório
directory-add = Adicionar
directory-add-play = Adicionar e reproduzir
directory-added = Já está nas suas estações
directory-searching = Buscando no radio-browser.info
directory-none = Nada no radio-browser.info corresponde a "{ $text }"
directory-failed = O radio-browser.info não respondeu: { $reason }
directory-bitrate = { $kbps } kbps

## Album grid panel
panel-title-album-grid = Grade de álbuns
grid-menu-scroll = Rolagem
order-key-artist = Artista
order-key-album = Álbum
order-key-track-number = Número da faixa
order-key-release-date = Data de lançamento
order-key-added = Data de inclusão
order-key-last-played = Última reprodução
order-key-modified = Data de modificação
order-key-intake = Data de chegada
order-key-plays = Reproduções
order-key-rating = Avaliação
order-key-length = Duração
order-key-tracks = Faixas
order-key-albums = Álbuns
order-key-file-name = Nome do arquivo
order-then = { $first }, depois { $second }
order-section = Ordenação
order-sort-by = Ordenar por
    .description = A ordem em que este painel lista seus itens; sob cabeçalhos, a ordem dos grupos
order-sort-groups-by = Ordenar grupos por
order-sort-tracks-by = Ordenar faixas por
order-first-in-list = Primeiros da lista
order-settings = Configurações de ordenação
order-reset = Redefinir ordenação
order-turn-tip = Inverter a ordem
order-pick-tip = Escolher uma ordenação
order-saved = Ordenações salvas
order-as-listed = Como listado
order-fields = Campos
order-apply-note = Aplicar a todos, em Configurações > Biblioteca, grava uma ordenação em cada painel que lista o mesmo que este, incluindo este. A gravação acontece uma vez, e a ordenação de cada painel continua sendo dele.
order-kind-tracks = Faixas
order-kind-albums = Álbuns
order-kind-artists = Artistas
order-kind-genres = Gêneros
order-kind-years = Anos
order-kind-original-years = Anos originais
order-kind-composers = Compositores
order-kind-release-type = Tipos de lançamento
order-kind-label = Gravadoras
order-kind-media = Mídias
order-kind-release-country = Países de lançamento
order-kind-work = Obras
order-kind-grouping = Agrupamentos
order-kind-conductor = Regentes
order-kind-lyricist = Letristas
order-kind-arranger = Arranjadores
order-kind-remixer = Remixadores
order-saved-intro = Uma ordenação salva aqui aparece em todas as listas de ordenação do seu tipo. O painel que a adota fica com uma cópia própria, então alterar ou excluir uma ordenação salva não muda nenhum painel. Uma ordenação à mão é lida daqui por todo painel ordenado por ela, então uma alteração aparece em todos.
order-saved-none = Nenhuma ordenação salva
order-new = Nova ordenação
order-editing = Editando { $name }
order-start-from = Partir de
order-unused = Não usados
order-ascending = Crescente
order-descending = Decrescente
order-name = Nome
order-apply-all = Aplicar a todos
order-apply-title = Aplicar "{ $order }" a todos?
order-apply-body = A ordenação é gravada em cada painel que tem esse tipo de lista, também nos layouts salvos. Um painel Biblioteca guarda uma ordenação para cada tipo de lista que pode mostrar, então todos a recebem. As ordenações que esses painéis tinham para esse tipo não são mantidas.
order-apply-kind = Lista: { $kind }
order-apply-open = Painéis na tela: { $count }
order-apply-stored = Painéis em layouts que não estão abertos: { $count }
order-apply-none = Nenhum painel na tela ou em um layout tem uma lista desse tipo
order-delete-body = Isto exclui a ordenação salva e deixa cada painel como está.
order-delete-by-hand-body = Isto exclui a ordenação e os nomes que ela contém. Cada painel ordenado por ela volta a ordenar por nome.
order-by-hand = À mão
order-by-fields = Por campos
order-by-hand-names = { $count ->
    [one] { $count } nome
   *[other] { $count } nomes
}
order-by-hand-intro = Ordene um painel Artistas por esta ordenação e depois arraste um artista sobre outro para colocá-lo naquele lugar. Os artistas sem lugar seguem em ordem de nome.
order-by-hand-hint = Arraste um artista sobre outro para colocá-lo naquele lugar
order-by-hand-missing = Não está na biblioteca
order-by-hand-take-out = Tirar de "{ $order }"
order-button = Botão de ordenação
    .description = Mostrar o botão de ordenação no cabeçalho do painel; a ordenação vale de qualquer forma
grid-letter-rail = Barra de salto
    .description = Iniciais, anos ou estrelas na borda da parede, conforme a ordenação; um clique pula para o começo da marca
grid-vertical-scroll = Rolagem vertical
grid-horizontal-scroll = Rolagem horizontal
grid-jump-to-playing = Ir para o álbum tocando
grid-library-empty = A biblioteca está vazia
grid-play-albums = Reproduzir { $count } álbuns
grid-vertical-layout = Layout vertical
    .description = Rolar o mural para cima e para baixo, com as linhas preenchendo a largura; desligado, ele rola para os lados, com as colunas preenchendo a altura
grid-follow-description = Rolar até o álbum que está tocando sempre que a faixa muda
grid-select-description = Selecionar o álbum que está tocando e rolar até ele sempre que a faixa muda, para que uma lista que segue a seleção o mostre. Logo depois que você rola a grade, só seleciona
grid-resume-description = Deslizar de volta para o álbum que está tocando depois que você para de navegar
grid-smooth-description = Deslizar até o álbum em vez de saltar
grid-section-dimming = Escurecimento
grid-section-tiles = Blocos
grid-dim-while-playing = Escurecer durante a reprodução
    .description = Apagar todas as capas menos a do álbum tocando; passar o mouse acende um bloco de novo
grid-dim-amount = Intensidade
    .description = Quanto as outras capas apagam; 100% as esconde
grid-desaturate = Dessaturar durante a reprodução
    .description = Deixar todas as capas menos a do álbum tocando em tons de cinza; passar o mouse traz a cor de um bloco de volta
grid-animated = Reproduz a capa animada do álbum sob o ponteiro, ou do álbum selecionado, a partir da pasta do álbum, como cover.gif, cover.webp ou cover.mp4
grid-always = Sempre
    .description = Manter as capas recuadas mesmo quando nada toca; só um bloco sob o mouse aparece por inteiro
grid-show-titles = Mostrar títulos
    .description = Imprimir o álbum e o artista sob cada capa em vez de só ao passar o mouse
grid-source-icon-description = Mostrar após o título o ícone do plugin ou servidor de onde o álbum vem. Álbuns locais e álbuns de várias fontes ficam sem ícone
grid-title-alignment = Alinhamento dos títulos
    .description = Alinhar as legendas sob suas capas
grid-tile-size = Tamanho do bloco
    .description = A maior aresta dos blocos de capa; as colunas dividem a largura do painel por igual
grid-gap = Espaço
    .description = Espaço entre as capas; zero as encosta umas nas outras
grid-art-rounding-description = Arredondar os cantos de cada capa; 100% é um círculo
grid-preset-spotlight = Destaque
grid-preset-compact = Compacto
grid-preset-browse = Explorar
grid-preset-shelf = Estante
grid-preset-new-arrivals = Novidades

## Settings: sidebar pages
settings-window-title = rox - Configurações
settings-page-appearance = Aparência
settings-page-application = Aplicativo
settings-page-audio = Áudio
settings-page-integrations = Integrações
settings-page-keymap = Atalhos
settings-page-layout = Layout
settings-page-library = Biblioteca
settings-page-mcp = MCP
settings-page-playback = Reprodução
settings-page-plugins = Plugins
settings-page-providers = Provedores
settings-page-radio = Rádio
settings-page-renderers = Renderizadores
settings-page-shader = Shader
settings-page-storage = Armazenamento
settings-page-workspace = Espaço de trabalho

## Settings: appearance
settings-appearance-backdrop-all-windows = Todas as janelas
    .description = Colocar o fundo também nas janelas filhas: configurações, editores, diálogos, painéis destacados. Desligado, o fundo e a transparência ficam só nas janelas do espaço de trabalho
settings-appearance-backdrop-strength = Intensidade do fundo
    .description = O quanto o fundo com a capa aparece atrás delas
settings-appearance-milkdrop-beat-sensitivity = Sensibilidade à batida
    .description = Com que facilidade o projectM conta algo como batida. Uma mixagem baixa pede mais do que uma alta
settings-appearance-milkdrop-color = Cores
    .description = Preset mantém as cores do arquivo. Paleta as repinta com o destaque e o realce do tema, e com as cores da capa quando há tema por música. Capa as repinta com as cores da capa que está tocando, com ou sem tema por música
settings-appearance-milkdrop-duration = Duração do preset
    .description = Quanto tempo um preset fica antes do próximo aparecer
settings-appearance-milkdrop-enabled = Fundo Milkdrop
    .description = Rodar uma visualização Milkdrop atrás do app inteiro enquanto a música toca
settings-appearance-milkdrop-error-title = O fundo Milkdrop não conseguiu iniciar
settings-appearance-milkdrop-fade-duration = Duração do fade
    .description = Quanto o fade dura, de saída ao pausar ou parar e de entrada ao tocar
settings-appearance-milkdrop-flip-horizontal = Inverter horizontalmente
    .description = Espelha o visual da esquerda para a direita
settings-appearance-milkdrop-flip-vertical = Inverter verticalmente
    .description = Espelha o visual de cima para baixo
settings-appearance-milkdrop-fps = Taxa de quadros máxima
    .description = O que a thread de render busca. 30 corta pela metade o custo de ler cada quadro de volta, e um fundo desfocado raramente precisa de mais
settings-appearance-milkdrop-ground = Fundo
    .description = Tema põe o visual sobre o fundo do tema e o imprime como tinta no tema claro. Escuro mantém o fundo escuro do preset, seja qual for o tema
settings-appearance-milkdrop-hard-cuts = Cortes secos
    .description = Deixar uma batida forte o bastante cortar direto para o próximo preset
settings-appearance-milkdrop-idle = Em repouso
    .description = O que o visual faz enquanto a reprodução está pausada ou parada. Segurar mantém o último quadro atrás do app. Fade leva ao fundo da capa e traz de volta ao tocar
settings-appearance-milkdrop-locked = Travar preset
    .description = Ficar no preset atual, entre faixas e reinícios
settings-appearance-milkdrop-preset = Preset
    .description = Qual preset o fundo mostra. Funciona sem nada tocando e volta depois de reiniciar
settings-appearance-milkdrop-rotation = Rotação
    .description = Quais presets Próximo, Anterior e a troca por tempo percorrem
settings-appearance-milkdrop-scale = Escala de renderização
    .description = Em que fração da resolução da janela a visualização é renderizada. Menos custa menos; um fundo tão suave raramente precisa de mais
settings-appearance-milkdrop-strength = Intensidade
    .description = Até onde a visualização chega por cima da capa desfocada
settings-appearance-renderer-all-windows = Todas as janelas
    .description = Desenhar também atrás dos painéis destacados, das configurações e dos diálogos. Cada janela roda sua própria cópia do renderizador, e cada cópia custa tanto quanto a primeira
settings-appearance-renderer-enabled = Fundo de renderizador
    .description = Deixar um renderizador desenhar atrás do app inteiro. Enquanto ele aparece, a janela desenha todo quadro, como no fundo Milkdrop
settings-appearance-renderer-renderer = Renderizador
    .description = O programa que desenha o fundo
settings-appearance-renderer-strength = Intensidade
    .description = O quanto a imagem do renderizador cobre o fundo da capa
settings-appearance-border = Borda
    .description = Uma linha em volta de cada painel, na cor definida para a Borda; um lado em zero não desenha nada
settings-appearance-chrome-side = Lado dos botões da janela
    .description = Em que ponta da barra de título própria do rox os botões ficam; desenhada onde o compositor não decora a janela e nas janelas secundárias sem moldura
settings-appearance-chrome-side-left = Esquerda
settings-appearance-chrome-side-right = Direita
settings-appearance-chrome-style = Estilo dos botões da janela
    .description = Como os botões da barra de título própria do rox são desenhados; desenhada onde o compositor não decora a janela e nas janelas secundárias sem moldura
settings-appearance-cjk-fonts-note = O texto em japonês, chinês ou coreano da sua biblioteca tenta cada fonte instalada, uma por uma. Isso deixa a rolagem lenta e desenha o texto numa fonte substituta. Instale as fontes Noto Sans CJK estáticas: noto-fonts-cjk-sans-static no NixOS, google-noto-sans-cjk-fonts no Fedora, noto-fonts-cjk no Arch, fonts-noto-cjk no Debian.
settings-appearance-cjk-fonts-title = Nenhuma fonte CJK de peso normal
settings-appearance-colors-locked-note = O tema da música está ligado, então a faixa que toca comanda estas cores e a exportação as salva. Desligue acima para editá-las
settings-appearance-design-mode = Modo de design
    .description = Adicionar, mover e remover painéis na janela. Desligado trava o layout; a página Layout continua editando-o
    .keywords = editar layout reorganizar bloquear design
settings-appearance-font = Fonte
    .description = A tipografia de todo o aplicativo; os painéis podem sobrescrevê-la nas configurações deles
settings-appearance-display-font = Fonte de destaque
    .description = A tipografia dos títulos grandes e dos números, como nas Linhas do tempo
    .keywords = fonte tipografia tipo texto
settings-appearance-font-size = Tamanho da fonte
    .description = O tamanho base a partir do qual o texto de cada painel escala; controles e ícones mantêm o tamanho
settings-appearance-hide-menubar = Ocultar a barra de menus
    .description = Ocultar a barra de menus e mostrá-la sobre o dock enquanto o Alt estiver pressionado. Dois toques no Alt a mantêm à mostra
settings-appearance-library-totals = Totais da biblioteca
    .description = O que a barra de menus mostra sobre a biblioteca. Clique com o botão direito no número para mudar por lá
settings-appearance-inverse-from-dark = Inverter a partir do tema escuro
settings-appearance-inverse-from-light = Inverter a partir do tema claro
settings-appearance-keep-theme = Manter o tema
    .description = Segurar o tema ativo mesmo quando o brilho de uma capa o viraria; o tema da música continua tingindo a cor
settings-appearance-margin = Margem
    .description = Recuar cada painel dentro da célula dele; um painel pode sobrescrever isso nas configurações dele
settings-appearance-os-decorations = Decorações do sistema
    .description = A barra de título e as bordas do sistema nas janelas principais; desligado, tudo depende dos controles de janela e dos painéis com âncora de arraste
settings-appearance-window-background = Fundo da janela
    .description = O que fica atrás do fundo com a capa e das superfícies: a cor do tema, a área de trabalho ou a área de trabalho desfocada. A opacidade da superfície e a intensidade do fundo decidem quanto aparece. Fosco fica igual a Transparente onde o sistema não consegue desfocar
settings-appearance-window-background-clear = Transparente
settings-appearance-window-background-frosted = Fosco
settings-appearance-window-background-solid = Sólido
settings-appearance-window-rounding = Arredondamento das janelas
    .description = Arredondar os cantos de todas as janelas cuja moldura o rox desenha; os cantos encostados na borda da tela continuam retos
settings-appearance-toast-place = Posição dos avisos
    .description = Onde as mensagens do rox aparecem em uma janela
settings-appearance-bare-child-windows = Janelas secundárias sem moldura
    .description = Com as Decorações do sistema desligadas, as configurações, os editores e os painéis destacados também perdem a moldura do sistema e desenham a barra de título própria do rox; a Borda de redimensionamento vale para elas também
settings-appearance-child-titlebar = Barra de título das janelas secundárias
    .description = A barra de título que o rox desenha nas janelas secundárias sem moldura; desligada, elas ficam sem nada em volta e o atalho Fechar janela as fecha
settings-appearance-padding = Espaçamento interno
    .description = Espaço dentro da borda de cada painel, mantido no fundo dele mesmo
settings-appearance-palette-export = Exportar
settings-appearance-palette-import = Importar
settings-appearance-panel-seams = Costuras dos painéis
    .description = O fio de cabelo entre os blocos de painel; desligado, as alças de redimensionamento ficam invisíveis, mas continuam arrastáveis
settings-appearance-resize-border = Borda de redimensionamento
    .description = Redimensionar as janelas principais arrastando as bordas; só vale com as Decorações do sistema desligadas, e desligar isso deixa o encaixe e o Win+seta como o jeito de redimensionar
settings-appearance-rounding = Arredondamento
    .description = Arredondar os cantos de cada painel para dentro do fundo
settings-group-album-art = Capa do álbum
settings-group-edges = Bordas e espaçamento
settings-group-sliders = Controles deslizantes
settings-group-presets = Predefinições
settings-group-beat = Resposta à batida
settings-group-performance = Desempenho
settings-group-look = Aparência
settings-group-device = Dispositivo
settings-group-format = Formato
settings-group-updates = Atualizações
settings-appearance-section-colors = Cores
settings-appearance-section-frame = Moldura
settings-appearance-section-interface = Interface
settings-appearance-section-window = Janela
settings-appearance-section-milkdrop = Fundo Milkdrop
settings-appearance-section-renderer = Fundo de renderizador
settings-appearance-section-theming = Tematização
settings-appearance-section-transparency = Transparência
settings-appearance-section-typography = Tipografia
settings-appearance-slider-knob = Pino da barra
    .description = A alça de arrastar de cada barra; desligado, só a trilha preenchida mostra o valor
settings-appearance-slider-rounding = Arredondamento das barras
    .description = Arredondar os cantos da trilha e do pino de cada barra; 0 deixa tudo quadrado
settings-appearance-song-theming = Tema da música
    .description = Tingir a paleta e colocar a capa da faixa que toca como fundo das janelas
settings-appearance-song-tint = Tintura da música
    .description = Até onde vai a cor da capa com Tema da música ligado: a paleta inteira, ou um leve toque nas superfícies e bordas com o destaque na cor da capa, que deixa o texto como o visual o tem
settings-appearance-song-tint-palette = Paleta inteira
settings-appearance-song-tint-surfaces = Superfícies e destaque
settings-appearance-surface-opacity = Opacidade da superfície
    .description = O quanto as superfícies do aplicativo cobrem o fundo. Janelas secundárias como Configurações mantêm pelo menos 75 %, assim como a barra de menus oculta enquanto aparece
settings-appearance-theme = Tema
    .description = A paleta que o aplicativo desenha e a que o editor de cores abaixo mira; Sistema segue a preferência clara ou escura do sistema operacional
settings-appearance-theme-dark = Escuro
settings-appearance-theme-light = Claro
settings-appearance-theme-system = Sistema
settings-appearance-ui-scale = Escala da interface
    .description = O tamanho de tudo nas janelas principais, incluindo texto e menus. Espaço de trabalho usa o tamanho que ele pede; Configurações, editores e outras janelas ficam em 100%
settings-appearance-ui-scale-workspace = Espaço de trabalho
settings-appearance-default-ui-scale = Escala da interface do espaço de trabalho
    .description = O tamanho que este espaço de trabalho pede. É salvo e exportado com ele e vale enquanto Escala da interface estiver em Espaço de trabalho
settings-appearance-workspace-icons = Ícones do espaço de trabalho
    .description = Desenhar os ícones que um espaço de trabalho traz no lugar dos embutidos; desligado mantém os embutidos em todo lugar

## Palette roles

# The colour roles a palette is made of, named in the Appearance page's
# grid, the panel colour overrides and every colour picker, with the
# groups the grid heads them with. Keyed by the role's saved name.
palette-group-core = Base
palette-group-surfaces = Superfícies
palette-group-tints = Tons
palette-group-ink = Primeiro plano
palette-role-accent = Destaque
palette-role-accent-hover = Destaque ao passar
palette-role-highlight = Realce
palette-role-border = Borda
palette-role-border-light = Borda clara
palette-role-text-bright = Texto claro
palette-role-text-on-accent = Texto sobre destaque
palette-role-bg-root = Fundo
palette-role-bg-panel = Painel
palette-role-bg-elevated = Elevado
palette-role-bg-header = Cabeçalho
palette-role-bg-menubar = Barra de menus
palette-role-bg-menu = Menu
palette-role-bg-control = Controle
palette-role-bg-menu-hover = Menu ao passar
palette-role-bg-control-active = Controle ativo
palette-role-bg-control-hover = Controle ao passar
palette-role-bg-input = Campo de entrada
palette-role-bg-toolbar = Barra de ferramentas
palette-role-text = Texto
palette-role-text-secondary = Secundário
palette-role-text-dim = Esmaecido
palette-role-text-muted = Suave
palette-role-text-faint = Fraco
palette-role-gridline = Linha de grade

## Settings: application
settings-application-refresh-shipped-workspaces = Atualizar os espaços de trabalho incluídos
    .description = Quando o rox é atualizado, um visual de um dos espaços de trabalho dele recebe a nova versão do que você não mudou: layouts, cores, ajustes, shaders e arquivos. O que você mudou fica, e o tamanho das janelas nunca muda
settings-application-check-updates = Verificar atualizações
    .description = Procurar uma versão mais nova do rox e do que foi instalado pelos complementos uma vez por dia quando o rox inicia; a janela Sobre verifica na hora de qualquer jeito
settings-application-prerelease-updates = Incluir versões candidatas
    .description = Oferecer também as versões candidatas, as prévias publicadas antes de uma versão para teste; uma build candidata vê a próxima de qualquer jeito
settings-application-download-updates = Baixar atualizações
    .description = Quando uma verificação encontra uma versão mais nova, baixar e deixar pronta em segundo plano; o próximo início a executa
settings-application-enable-ai = Ativar recursos de IA
    .description = Deixar ferramentas de IA conversarem com o rox: adiciona suporte a MCP e os downloads de modelos de ML, com as páginas deles entrando na barra lateral.
settings-application-enable-ctl = Ativar o rox ctl
    .description = Responder ao rox ctl, a ferramenta de desenvolvimento que controla um rox em execução pelo terminal. Ele verifica isso a cada comando, então enquanto estiver desligado cada comando é recusado com o motivo
settings-application-lock-panel-resize = Travar o redimensionamento dos painéis
    .description = As divisões dos painéis só mudam de tamanho com o Modo de design ligado, para que um arraste perto de uma costura não desloque um layout pronto
settings-application-menu-entry = Entrada no menu de aplicativos
    .description = Uma entrada de lançador e as associações de arquivo para este AppImage, sempre apontando para onde o arquivo estiver
settings-application-portable-copying = Copiando dados
settings-application-portable-mode = Modo portátil
    .description = Manter configurações, biblioteca e caches numa pasta rox-data ao lado do executável, para que o player viaje com os dados dele. Desligar volta para a pasta do sistema e deixa a rox-data onde está
settings-application-portable-not-writable = A pasta do aplicativo não permite escrita
settings-application-portable-restart-note = Vale a partir do próximo início; esta execução continua na pasta atual
settings-application-remain-in-tray = Continuar na bandeja
    .description = Manter a música tocando quando a última janela fecha, com o ícone da bandeja (o dock no macOS) como o caminho de volta
settings-application-remain-in-tray-unavailable = Esta área de trabalho não está mostrando ícones na bandeja agora, então fechar a última janela vai encerrar o rox
settings-application-mini-on-top = Player mini sempre no topo
    .description = Manter a janela acima das outras enquanto ela está no layout mini. É a mesma fixação que o botão de fixar dos controles de janela define ali
settings-application-track-notifications = Notificações de faixa
    .description = Mostrar uma notificação com o título, o artista e a capa quando uma nova faixa começa. Nenhuma aparece enquanto uma janela do rox está em foco
settings-application-track-notifications-blocked = As notificações do rox estão desativadas nas configurações do sistema, então nenhuma vai aparecer até você permiti-las lá
settings-application-section-ai = IA
settings-application-section-control-socket = Socket de controle
settings-application-section-data = Dados
settings-application-section-desktop = Área de trabalho
settings-application-section-startup = Início
settings-application-section-search = Busca
settings-application-section-window = Janela
settings-application-socket-path = Caminho do socket
    .description = A interface de máquina do rox enquanto ele roda: JSON-RPC sobre um socket local, atrelado a esta pasta de dados. O proxy rox-mcp atende clientes MCP por ela

## Settings: audio
settings-audio-broadcast-bitrate = Bitrate
    .description = O que o codificador MP3 gasta por segundo de transmissão
settings-audio-broadcast-enable = Transmitir para o Icecast
    .description = Empurrar o que o rox toca para um servidor icecast como cliente de origem, codificado em MP3. O mount, os ouvintes e a cara pública são todos do icecast; o rox só conecta para fora, e um servidor inalcançável nunca encosta na reprodução local
settings-audio-broadcast-host-placeholder = host do icecast
settings-audio-broadcast-login = Login de origem
    .description = As credenciais de origem do icecast, o usuário e a senha que a configuração dele define
settings-audio-broadcast-mount = Mount
    .description = O mount que os ouvintes sintonizam, e o nome da transmissão que ele anuncia
settings-audio-broadcast-name-placeholder = Nome da transmissão
settings-audio-broadcast-password-placeholder = Senha de origem
settings-audio-broadcast-server = Servidor
    .description = O host e a porta do servidor icecast
settings-audio-broadcast-tls = Conexão criptografada
    .description = Envia o login de origem e a transmissão por TLS. A porta precisa ser uma em que o icecast aceite TLS, e o certificado precisa corresponder ao host e vir de uma autoridade pública, ou o rox não conecta. Desativado, o login e a transmissão saem sem criptografia
settings-audio-broadcast-user-placeholder = source
settings-audio-crossfade = Crossfade
    .description = Quanto tempo uma faixa se sobrepõe à seguinte. O crossfade é para o embaralhar e os pulos, então as transições do próprio álbum ficam intactas a menos que a linha abaixo diga o contrário. Zero desliga
    .keywords = crossfade transicao sobreposicao sem intervalo
settings-audio-equalizer-note = Dez bandas de oitava sobre a saída. Ele abre numa janela própria, já que se mexe nele com a música tocando em vez de ajustar uma vez só
settings-audio-exclusive-mode = Modo exclusivo
    .description = Tomar o dispositivo só para o rox e rodá-lo na taxa do próprio arquivo onde o hardware aceitar; desligado, ele divide o mixer do sistema com todo o resto do desktop
settings-audio-fade-inside-albums = Cruzar dentro dos álbuns
    .description = Sobrepor também as faixas que pertencem ao mesmo disco. Desligado, as emendas de um disco ficam exatamente como foram masterizadas, que é onde a reprodução sem intervalo mais importa
settings-audio-open-equalizer = Abrir equalizador
settings-audio-output-buffer = Buffer
    .description = Quanto áudio a placa segura de cada vez. Mais curto reage mais rápido e estala mais cedo numa máquina ocupada; mais longo é mais seguro e mais preguiçoso
settings-audio-output-buffer-default = Padrão (10 ms)
settings-audio-output-device = Dispositivo
    .description-default = O padrão do sistema segue o que o desktop estiver usando
    .description-linux = O exclusivo toma uma placa direto do kernel, então a lista traz placas de som em vez das saídas do desktop. Bluetooth e outros dispositivos de servidor de som não têm placa para tomar e só aparecem com o exclusivo desligado
    .description-other = O exclusivo toma o dispositivo só para o rox, então nada mais no desktop consegue soar por ele até o modo ser desligado
settings-audio-output-device-system-default = Padrão do sistema
settings-audio-output-experimental-badge = Experimental
settings-audio-output-experimental-tooltip = O backend exclusivo desta plataforma foi escrito a partir do contrato de áudio documentado dela, mas nunca rodou em hardware real pelos desenvolvedores. Ele deve tomar o dispositivo ou cair para o compartilhado com um motivo, nunca ficar mudo. Se der problema, desligue e conte o que aconteceu pelo botão ao lado deste selo.
settings-audio-output-format = Formato
    .description = O que o rox entrega à placa. Uma placa que não aceita a escolha roda o formato mais largo que tem, e o status abaixo mostra qual
settings-audio-output-format-f32 = Ponto flutuante de 32 bits
settings-audio-output-format-s16 = Inteiro de 16 bits
settings-audio-output-format-s32 = Inteiro de 32 bits
settings-audio-output-format-widest = O mais largo disponível
settings-audio-output-issue-tooltip = Relate como o modo exclusivo se comportou nesta máquina. Abre uma issue no GitHub com a plataforma e o stream negociado já preenchidos.
settings-audio-output-mode-exclusive = Exclusivo
settings-audio-output-mode-shared = Compartilhado
settings-audio-output-not-built = Não compilado para esta plataforma
settings-audio-output-rate-follow = Seguir o arquivo
settings-audio-output-sample-rate = Taxa de amostragem
    .description = Seguir reabre o dispositivo na taxa de cada arquivo, o que custa uma pausa na fronteira onde a taxa muda; fixar uma taxa nunca paga isso e reamostra tudo que não bate
settings-audio-output-status-error-hint = Escolha outro dispositivo, ou desligue o exclusivo
settings-audio-output-status-error-title = Sem saída
settings-audio-output-status-idle-hint = Comece uma faixa para ver o formato que o dispositivo aceitou
settings-audio-output-status-idle-title = Nada tocando
settings-audio-replaygain-level-by = Nivelar por
    .description = Tocar cada faixa na sonoridade que as tags de ReplayGain mediram, para que o aleatório pare de pular entre masterizações. Faixa nivela cada arquivo por conta própria; Álbum usa o ganho do disco em todas as faixas dele, o que mantém as passagens quietas e altas do álbum onde foram colocadas
    .keywords = normalizacao volume nivelamento sonoridade
settings-audio-replaygain-measure-missing-button = Medir o que falta
settings-audio-replaygain-measure-new = Medir arquivos novos
    .description = Mede cada arquivo que a monitoração adiciona, depois que a sincronização assenta, e salva os ganhos onde Salvar ganhos medidos apontar. Ligar isso oferece medir primeiro os arquivos que ainda faltam. Depois ele só vê o que chega de novo
settings-audio-replaygain-measuring-progress = Medindo { $done } de { $total }
settings-audio-replaygain-measuring-start = Medindo: descobrindo o que falta
settings-audio-replaygain-mode-album = Álbum
settings-audio-replaygain-mode-off = Desligado
settings-audio-replaygain-mode-track = Faixa
settings-audio-replaygain-preamp = Pré-amplificação
    .description = Somado a todo ganho marcado nas tags. A referência do ReplayGain fica abaixo de onde os discos modernos são cortados, então uma biblioteca nivelada toca mais baixo que a mesma biblioteca crua; é aqui que isso volta. Um reforço nunca satura: o pico marcado nas tags o limita
settings-audio-replaygain-save = Salvar ganhos medidos
    .description = Onde a passagem de medição coloca os números dela. O banco de dados da biblioteca deixa seus arquivos intactos; as tags colocam os mesmos valores onde todo outro player os lê, ao custo de reescrever os arquivos de áudio
settings-audio-replaygain-status-measured = Todas as { $total } faixas escaneadas têm um ganho para nivelar, e o rox mediu { $measured } delas
settings-audio-replaygain-status-tagged = Todas as { $total } faixas escaneadas têm tags de ReplayGain
settings-audio-replaygain-untagged = Arquivos sem tags
    .description = Com que ganho toca um arquivo sem tags de ReplayGain. Nada o mediu, então isto é um palpite no lugar de uma medição. Deixe em zero e as faixas sem tags tocam como sempre tocaram
settings-audio-replaygain-status-none = Nenhuma das { $total } faixas varridas tem um ReplayGain para nivelar. Medir as que faltam analisa e salva os números
settings-audio-replaygain-status-partial = { $covered } de { $total } faixas varridas têm um ganho para nivelar, { $measured } delas medidas pelo rox. As outras { $missing } tocam na configuração para faixas sem tag
settings-audio-section-broadcast = Transmissão
settings-audio-section-equalizer = Equalizador
settings-audio-section-output = Saída
settings-audio-section-listening = Audição
settings-audio-section-replaygain = ReplayGain
settings-audio-transport = Transporte
    .description = Iniciar e parar sem sair desta página, já que as configurações dela são julgadas de ouvido
settings-audio-volume-boost = Reforço de volume
    .description = Deixa o volume passar de 100%, até 200%. Acima de 100% faixas altas podem distorcer, já que nada segura o nível

## Settings: integrations
settings-integrations-discord-enable = Ativar Rich Presence
    .description = Mostrar a atividade do rox no Discord enquanto a música toca
settings-integrations-discord-art-intro = O Discord não mostra imagens deste computador, então a capa do cartão é buscada online pelas tags da faixa, com os serviços em Provedores, Capas. Ela pode ser diferente da arte no rox. Sem uma correspondência próxima, ou com todos os serviços desligados, o cartão mostra o ícone do rox
settings-integrations-discord-first-line = Primeira linha
    .description = A primeira linha do cartão, abaixo do rox, e o que a lista de membros repete por padrão
settings-integrations-discord-hover-line = Tooltip da capa
    .description = O texto atrás da capa, ao passar o ponteiro. Vazio deixa a capa sem tooltip
settings-integrations-discord-line-off = Vazia, então o cartão deixa esta linha de fora
settings-integrations-discord-line-preview = Prévia: { $line }
settings-integrations-discord-second-line = Segunda linha
    .description = A segunda linha do cartão. Deixe vazia para tirá-la do cartão
settings-integrations-discord-show-lastfm = Mostrar botão do Last.fm
    .description = Incluir um botão clicável 'Ver no Last.fm' no status do Discord
settings-integrations-discord-show-youtube = Mostrar botão do YouTube
    .description = Incluir um botão clicável 'Buscar no YouTube' no status do Discord
settings-integrations-discord-status-line = Linha de status
    .description = O que o Discord mostra ao lado do seu nome na lista de membros
settings-integrations-discord-status-line-app = Nome do app
settings-integrations-discord-status-line-first = Primeira linha
settings-integrations-discord-status-line-second = Segunda linha
settings-integrations-ffmpeg-binary = Binário do FFmpeg
    .description = Qual ffmpeg roda as conversões; deixe vazio para usar um build na pasta de dados do rox, depois Pastas de programas, o PATH e o que o rox baixou
settings-integrations-ffmpeg-downloaded = Baixado pelo rox, { $size } no disco
settings-integrations-ffmpeg-fail-note = Converter arquivos e reproduzir capas em vídeo exige um ffmpeg que funcione
settings-integrations-ffmpeg-fail-title = Este ffmpeg não rodou
settings-integrations-ffmpeg-missing-note = Ele é necessário para converter arquivos e reproduzir capas em vídeo. Instale o ffmpeg, aponte o caminho para um binário ou configure-o aqui.
settings-integrations-ffmpeg-missing-note-flatpak = Ele é necessário para converter arquivos e reproduzir capas em vídeo. Configure-o aqui ou coloque um build estático do ffmpeg na pasta de dados do rox; um instalado no sistema não roda dentro do sandbox.
settings-integrations-ffmpeg-missing-title = Nenhum ffmpeg funcional encontrado
settings-integrations-ffmpeg-ok-note = O ffmpeg funciona. Converter está disponível.
settings-integrations-ffmpeg-reveal = Mostrar pasta de dados
settings-integrations-ffmpeg-test = Testar
settings-integrations-lastfm-api-key-row = Chave de API
settings-integrations-lastfm-hearts = { $n ->
    [one] { $n } curtida
   *[other] { $n } curtidas
}
settings-integrations-lastfm-import-loved = Importar faixas curtidas
settings-integrations-lastfm-import-plays = Importar reproduções
    .description = Preencher contagens e histórico de reprodução a partir dos scrobbles do Last.fm
settings-integrations-lastfm-import-plays-button = Importar reproduções
settings-integrations-lastfm-intro-builtin = Conecte sua conta do Last.fm: autorize o rox no navegador e as faixas tocadas viram scrobbles lá
settings-integrations-lastfm-intro-custom = Esta build não traz identidade de api, então o scrobbling precisa da sua própria conta de api (Last.fm/api/account/create); cole a chave e o segredo compartilhado, depois conecte
settings-integrations-lastfm-key-placeholder = Chave de API
settings-integrations-lastfm-love-failed = A última falhou: { $error }
settings-integrations-lastfm-love-pending = { $hearts } esperando para enviar
settings-integrations-lastfm-love-pending-failed = { $hearts } esperando para enviar, última tentativa: { $error }
settings-integrations-lastfm-secret-placeholder = Segredo compartilhado
settings-integrations-lastfm-secret-row = Segredo compartilhado
settings-integrations-lastfm-status-elsewhere = Conectado em outra instalação do rox; cada uma autoriza sob a própria identidade de api, então conecte esta também
settings-integrations-librefm-intro = Conecte sua conta do Libre.fm: autorize o rox no navegador e as faixas tocadas viram scrobbles lá assim que passam do limiar
settings-integrations-listenbrainz-api-url = URL da API
settings-integrations-listenbrainz-api-url-placeholder = https://api.listenbrainz.org/1/
settings-integrations-listenbrainz-get-token = Obter token
settings-integrations-listenbrainz-intro = Cole o token de usuário de listenbrainz.org/settings. As audições são enviadas assim que uma faixa passa do limiar de scrobble.
settings-integrations-listenbrainz-token-placeholder = Token
settings-integrations-listenbrainz-token-row = Token de usuário
settings-integrations-love-favourites = Curtir os favoritos
    .description = Espelhar as curtidas no Last.fm como faixas curtidas; tirar uma curtida a remove de lá também
settings-integrations-scrobble-connect = Conectar
settings-integrations-scrobble-disconnect = Desconectar
settings-integrations-scrobble-finish-connecting = Concluir a conexão
settings-integrations-scrobble-failed-session = não foi possível confirmar o login: { $reason }
settings-integrations-scrobble-failed-token = não foi possível obter um token de login: { $reason }
settings-integrations-scrobble-reply-missing = a resposta não trouxe { $field }
settings-integrations-scrobble-reconnect = Reconectar
settings-integrations-scrobble-status-checking = Verificando o token
settings-integrations-scrobble-status-confirming = Confirmando...
settings-integrations-scrobble-status-connected = Conectado como { $username }
settings-integrations-scrobble-status-failed = A conexão falhou: { $error }
settings-integrations-scrobble-status-invalid = O { $service } rejeitou esse token
settings-integrations-scrobble-status-not-connected = Não conectado
settings-integrations-scrobble-status-rejected = O { $service } rejeitou a sessão e ela foi descartada. Conecte de novo para continuar fazendo scrobble
settings-integrations-scrobble-status-requesting = Pedindo um token...
settings-integrations-scrobble-status-waiting = Autorize o rox no navegador, depois conclua a conexão
settings-integrations-scrobble-threshold = Limiar de scrobble
    .description = Quanto de uma faixa precisa tocar antes de virar scrobble, em todos os serviços conectados; a barra de posição e a forma de onda podem marcar isso
settings-integrations-scrobble-tracks = Fazer scrobble das faixas
    .description = Enviar as faixas tocadas para todos os serviços conectados assim que passarem do limiar
settings-integrations-scrobble-working = Trabalhando...
settings-integrations-section-conversion = Conversão
settings-integrations-section-discord = Discord Rich Presence
settings-integrations-section-lastfm = Last.fm
settings-integrations-section-librefm = Libre.fm
settings-integrations-section-listenbrainz = ListenBrainz
settings-integrations-section-scrobbling = Scrobbling
settings-integrations-subsonic-connect = Conectar
settings-integrations-subsonic-credentials = Acesso
    .description = A conta no servidor; a senha fica em accounts.json, nunca em settings.json
settings-integrations-subsonic-name = Nome
    .description = Como o rox chama este servidor; enquanto estiver vazio, o endereço fica no lugar
settings-integrations-subsonic-name-placeholder = Casa
settings-integrations-subsonic-new = Novo servidor
settings-integrations-subsonic-password-placeholder = Senha
settings-integrations-subsonic-remove = Remover servidor
    .description = Esquece o acesso a este servidor e apaga as faixas dele da biblioteca; desativá-lo as mantém, ocultas
settings-integrations-subsonic-server = Servidor
    .description = O endereço do servidor com http:// ou https://, e sem /rest no final
settings-integrations-subsonic-status-failed = Não foi possível alcançar o servidor: { $error }
settings-integrations-subsonic-status-ok = Conectado a { $server }
settings-integrations-subsonic-sync-count = { $n ->
    [one] { $n } faixa, última sincronização em { $date }
   *[other] { $n } faixas, última sincronização em { $date }
}
settings-integrations-subsonic-sync-failed = A sincronização falhou: { $error }
settings-integrations-subsonic-sync-never = Nunca sincronizado
settings-integrations-subsonic-sync-now = Sincronizar agora
    .description = Pergunta ao servidor o que ele tem e alinha a biblioteca com isso; as faixas que ele não lista mais saem
settings-integrations-subsonic-syncing = Sincronizando o álbum { $done } de { $total }
settings-integrations-subsonic-url-placeholder = https://musica.example.com
settings-integrations-subsonic-use = Usar este servidor
    .description = Lê a biblioteca dele e toca a partir dela; desativado, as faixas dele ficam na biblioteca, ocultas
settings-integrations-subsonic-user-placeholder = Usuário
settings-integrations-subsonic-report-plays = Informar reproduções
    .description = Diz ao servidor o que está tocando e conta uma reprodução lá quando a faixa passa do limiar de scrobble; só enquanto Fazer scrobble das faixas estiver ligado
settings-integrations-subsonic-sync-at-launch = Sincronizar ao iniciar
    .description = Alinha a biblioteca com este servidor toda vez que o rox abre; desligado, só Sincronizar agora faz isso

## Settings: keymap
settings-keymap-clash = { $chord } também é { $other }; só um dos dois vai disparar
settings-keymap-drag-cancel = Cancelar um arrasto
    .description = O painel fica onde estava, sem mover nada
settings-keymap-drag-panel = Mover um painel
    .description = Com o modo de design ligado, pressione em qualquer ponto de um painel e arraste-o para outro lugar
settings-keymap-drag-tab = Mover uma aba
    .description = Com o modo de design ligado, arraste um painel pela aba
settings-keymap-global = Definir uma tecla que também funcione em outros aplicativos
settings-keymap-global-recording = Pressione uma combinação ou uma tecla F
settings-keymap-global-refused = { $chord } não está disponível. Outro aplicativo pode estar usando.
settings-keymap-global-unavailable = Esta área de trabalho não oferece atalhos globais para aplicativos
settings-keymap-not-bound = Sem atalho
settings-keymap-recording = Pressione as teclas
settings-keymap-recording-held = Segure teclas modificadoras ou pressione um atalho
settings-keymap-restore = Restaurar
settings-keymap-restore-all = Restaurar todos os atalhos
    .description = Devolver cada comando às teclas com que ele vem de fábrica, inclusive as que esta build não tem mais linha para mostrar
settings-keymap-section-defaults = Padrões
settings-keymap-section-dragging = Arrastar painéis
settings-keymap-undo = Desfazer
settings-keymap-undo-last = Desfazer a última restauração
    .description = Trazer de volta os atalhos que a última restauração descartou, de uma linha ou de todas

## Settings: library
settings-library-acoustic-all-described = Todas as { $total } faixas escaneadas estão descritas por { $label }
settings-library-acoustic-auto = Descrever arquivos novos
    .description = Descreve cada arquivo que a monitoração adiciona, depois que a sincronização assenta. Desligado, os arquivos novos esperam por Analisar o que falta. Ligar isso oferece analisar primeiro os arquivos que ainda faltam. Depois ele só vê o que chega de novo
settings-library-acoustic-enable = Descrever como as faixas soam
    .description = Descobrir como cada faixa soa, para que a biblioteca consiga achar música parecida com o que está tocando. Tudo roda nesta máquina, e descrever uma biblioteca grande demora um bom tempo
    .keywords = similar som impressao descrever
settings-library-acoustic-extractor = Extrator
settings-library-acoustic-extractor-model = Modelo
settings-library-acoustic-fallback = Analisando
settings-library-acoustic-partial = { $label } descreve { $done } de { $total } faixas escaneadas. Analisar o que falta cuida do resto
settings-library-acoustic-progress = { $running } está em { $done } de { $total }
settings-library-acoustic-progress-start = { $running }: descobrindo o que falta
settings-library-acoustic-save = Salvar descrições
    .description = Onde ficam as descrições. Só o banco de dados deixa seus arquivos intactos. As tags também gravam uma cópia em cada arquivo, que sobrevive a uma biblioteca reconstruída ou a uma troca de máquina, ao custo de reescrever o áudio. As tags valem para MP3, FLAC, Opus, WavPack, Monkey's Audio e Musepack; os outros formatos ficam com a cópia no banco de dados
settings-library-add-folder = Pasta...
settings-library-add-subsonic = Servidor Subsonic...
settings-library-col-source = Fonte
settings-library-duplicates = Duplicatas...
settings-library-embed-button = Incorporar metadados salvos...
settings-library-exclude-col = Excluídos
settings-library-exclude-intro = Arquivos e pastas que a biblioteca deixa de fora de todas as fontes acima. Um nome como *.tmp vale em qualquer lugar, e um caminho como Live/** começa no topo de cada pasta. Maiúsculas e minúsculas não importam, e uma pasta que bate é pulada inteira. Os arquivos em si ficam onde estão
settings-library-exclude-invalid = Não dá para ler esse padrão: { $reason }
settings-library-exclude-none = Nada excluído
settings-library-exclude-nudge = Padrões mudaram: a vigilância acompanha na hora. As faixas que já estão na biblioteca ficam até você apertar Reescanear no cabeçalho Fontes lá em cima
settings-library-exclude-placeholder = *.tmp ou Live/**
settings-library-folder-col-albums = Álbuns
settings-library-folder-col-size = Tamanho
settings-library-folder-col-tracks = Faixas
settings-library-folders-intro = Pastas e servidores de onde a biblioteca é lida; remover um tira as faixas dele do catálogo e deixa em paz os arquivos de uma pasta
settings-library-genre-separator-nudge = Separadores mudaram: a navegação acompanha na hora. As listas de gênero guardadas por varreduras anteriores mantêm a forma antiga até você apertar Reescanear no cabeçalho Fontes lá em cima
settings-library-intake-again = Redefinir a data de chegada...
settings-library-intake-created = Data de criação do arquivo
    .description = Quando o arquivo foi criado neste disco. Copiar um arquivo cria um novo, então uma biblioteca copiada recebe a data da cópia. Alguns discos não guardam essa data
settings-library-intake-created-note = Copiar um arquivo cria um novo, então uma biblioteca copiada recebe a data da cópia como data de criação. Alguns discos não guardam essa data.
settings-library-intake-first = A primeira disponível
settings-library-intake-modified = Data de modificação
    .description = Quando o arquivo foi alterado pela última vez
settings-library-intake-oldest = A mais antiga
settings-library-intake-order = Usa a primeira destas que tiver data
settings-library-intake-rule = Como definir a data de chegada
    .description = Cada faixa nova recebe uma data, e avaliar ou etiquetar o arquivo depois não a muda. Datas anteriores a 1970 ou no futuro são puladas. Uma mudança aqui vale para as faixas adicionadas a partir de agora
settings-library-intake-scanned = Data de escaneamento
    .description = Quando o rox viu a faixa pela primeira vez
settings-library-merge-case = Unificar variações de caixa
    .description = Rock e rock contam como um só gênero, artista ou álbum, mostrado na grafia que a maioria das faixas usa. Os arquivos mantêm as tags como estão escritas
settings-library-nameless-last = Ordenar artistas e álbuns desconhecidos por último
    .description = Na ordem por nome, as faixas sem artista do álbum vêm depois de todos os artistas com nome, e as faixas sem álbum depois dos álbuns do seu artista. Um gênero, compositor ou ano ausente faz o mesmo. Desativado, vêm primeiro
settings-library-no-sources = Nenhuma fonte ainda
settings-library-portal-hint = Troque /path/to pelo local real da pasta.
settings-library-portal-note = Funciona, mas é lento para uma biblioteca e o rox não consegue monitorar mudanças nela. Dê ao rox o local real da pasta, depois remova e adicione de novo:
settings-library-portal-title = O rox chega a esta pasta pelo portal de arquivos
settings-library-repair-tags = Reparar tags...
settings-library-section-names = Nomes e tags
settings-library-section-sources = Fontes
settings-library-section-stored-metadata = Metadados salvos
settings-library-section-tempo = Análise de andamento
settings-library-source-off = Desativado
settings-library-source-on = Ativado
settings-library-source-synced = Sincronizado em { $date }
settings-library-split-genres = Separar gêneros em vírgulas e barras
    .description = "Dubstep, Trap" e "Drum & Bass / Neurofunk" contam como dois gêneros cada. Ponto e vírgula sempre separa. Desligado, um nome com barra fica inteiro, para as tags em que significa um gênero só. Os arquivos mantêm as tags como estão escritas
settings-library-subsonic-add-note = Funciona com qualquer servidor que fale a API do Subsonic
settings-library-subsonic-add-title = Adicionar um servidor Subsonic
settings-library-tempo-auto = Medir o andamento de arquivos novos
    .description = Conta as batidas de cada arquivo que a monitoração adiciona, depois que a sincronização assenta. Desligado, os arquivos novos esperam por Analisar o que falta. Ligar isso oferece medir primeiro os arquivos que ainda faltam. Depois ele só vê o que chega de novo
settings-library-tempo-embed = Escrever nos arquivos...
settings-library-tempo-enable = Descobrir a que velocidade as faixas correm
    .description = Contar as batidas das faixas cujas tags não dizem, para que a biblioteca possa mostrar e ordenar por andamento. Tudo roda nesta máquina, os números vão para o banco de dados da biblioteca, e seus arquivos ficam intactos
settings-library-tempo-progress = Medindo o andamento de { $done } de { $total }
settings-library-tempo-progress-start = Descobrindo o que falta
settings-library-tempo-refused = { $count ->
    [one] . O rox não conseguiu contar a batida de 1 faixa, então Analisar o que falta deixa ela de lado
   *[other] . O rox não conseguiu contar a batida de { $count } faixas, então Analisar o que falta deixa elas de lado
}
settings-library-tempo-retry = Tentar de novo as recusadas
settings-library-tempo-status-measured = Todas as { $total } faixas escaneadas têm andamento, e o rox descobriu { $measured } delas
settings-library-tempo-status-measured-some = { $covered } de { $total } faixas escaneadas têm andamento, e o rox descobriu { $measured } delas
settings-library-tempo-status-none = { $total ->
    [one] A única faixa escaneada não diz em que andamento toca. Analisar o que falta descobre
   *[other] Nenhuma das { $total } faixas escaneadas diz em que andamento toca. Analisar o que falta descobre
}
settings-library-tempo-status-partial = { $covered } de { $total } faixas escaneadas têm andamento, e o rox descobriu { $measured } delas. Analisar o que falta cuida das outras { $missing }
settings-library-tempo-status-tagged = Todas as { $total } faixas escaneadas têm uma tag de andamento
settings-library-tempo-status-tagged-some = { $covered } de { $total } faixas escaneadas têm uma tag de andamento
settings-library-unreachable-tip = O rox não chega a esta pasta. As faixas dela continuam na biblioteca, mas não tocam até ela voltar.
settings-library-watch-folders = Monitorar pastas
    .description = Absorver na biblioteca os arquivos adicionados, editados e apagados conforme acontecem, sem uma nova varredura manual
settings-library-write-stored = Escrever o que está salvo dentro dos arquivos
    .description = As configurações de salvamento valem a partir da próxima escrita, então o que foi salvo antes de mudar para Tags está só no rox. Isto grava nos arquivos as letras, ganhos, descrições e andamentos que o rox tem, onde outros players podem lê-los. Nada é recalculado
settings-show-readings = Mostrar leituras
    .description = Coloca a leitura romanizada depois de um nome numa grafia que este alfabeto não sabe pronunciar: 秋ノ風 (Aki no kaze). A leitura é o nome de ordenação do nome, então um nome sem ele, ou um nome latino, não mostra nenhuma
settings-track-leading-zero = Zero à esquerda nos números de faixa
    .description = Mostra 01 onde a tag diz 1, em qualquer lugar onde apareça um número de faixa

## Settings: MCP
settings-mcp-client-config = Configuração do cliente
    .description = Cole na lista de servidores de um cliente MCP (Claude Code, Claude Desktop, ou qualquer outro) para deixá-lo consultar o rox sobre a biblioteca, o que está tocando e o transporte. O rox precisa estar rodando; as ferramentas passam pelo socket de controle dele
settings-mcp-enable = Ativar o servidor MCP
    .description = Responder a chamadas de ferramenta dos clientes MCP conectados. O proxy verifica isso a cada chamada, então enquanto estiver desligado os clientes são recusados com o motivo; a configuração abaixo pode ser feita de qualquer jeito
settings-mcp-plugins = Deixar clientes MCP usarem plugins
    .description = Permitir que clientes conectados naveguem e pesquisem nos plugins e executem as ações que eles declaram. O que um plugin responde chega ao modelo como está, e uma ação age sobre o serviço do plugin como se fosse escolhida num menu. Toda ação executada por um cliente mostra um aviso

## Settings: ML models
settings-mlmodels-checking = Verificando...
settings-mlmodels-choose-file = Escolher arquivo
settings-mlmodels-custom-description-empty = Aponte o rox para um checkpoint PANNs CNN10 seu, em safetensors. Ele é lido onde está e nomeado pelo hash, então um segundo checkpoint descreve a biblioteca separadamente em vez de reaproveitar as coordenadas do primeiro
settings-mlmodels-download-failed = Não foi possível baixar { $label }: { $reason }
settings-mlmodels-downloading = Baixando { $label }: { $done } de { $total }
settings-mlmodels-stopping = Parando o download de { $label }
settings-dictionary-description = { $summary }. { $licence }
settings-dictionary-download-failed = Não foi possível baixar o dicionário: { $reason }
settings-dictionary-downloading = Baixando o dicionário: { $done } de { $total }
settings-dictionary-heading = Romanização
settings-dictionary-stopping = Parando o download do dicionário
settings-mlmodels-fallback-model = modelo
settings-mlmodels-fallback-the-model = O modelo
settings-mlmodels-kind-custom = Personalizado
settings-mlmodels-kind-recommended = Recomendado
settings-mlmodels-pass-stopped = A última passagem parou: { $reason }
settings-mlmodels-weights-file = Arquivo de pesos

## Settings: playback
settings-playback-continuation-continue = Continuar
    .description = Seguir descendo a lista de onde você começou, depois o resto da biblioteca atrás dela. Toque um álbum do meio de uma visualização e a visualização continua
settings-playback-continuation-off = Desligado
    .description = Nada reabastece a fila; a reprodução para no fim dela
settings-playback-continuation-weighted = Ponderado
    .description = Sortear da biblioteca inteira, o que você nunca tocou primeiro e o que ouviu há pouco por último
settings-playback-keep-groupings = Manter agrupamentos juntos
    .description = As faixas de um álbum com o mesmo agrupamento tocam uma depois da outra, na ordem do álbum, com a ordem de reprodução em Aleatória ou Similar. Para criar um grupo, selecione as faixas, edite as tags e dê a elas o mesmo agrupamento
settings-playback-grouping-adds = Adicionar parte de um agrupamento
    .description = Um agrupamento são as faixas de um álbum com a mesma tag Agrupamento. Isto é o que entra quando você adiciona algumas à fila ou a uma playlist e deixa o resto de fora. Tocar uma faixa nunca adiciona outras
settings-playback-keep-playing = Continuar tocando
    .description = O que toca quando a fila acaba. O que ele escolhe entra na linha do tempo como qualquer outra coisa, onde você pode ver e remover. Com a Ordem de reprodução em Similar, ele continua achando faixas parecidas com aquela com que você começou, seja qual for esta opção
    .keywords = continuacao reabastecer reproducao automatica fila
settings-playback-resume-long = Retomar faixas longas
    .description = Retoma uma faixa longa de onde você parou: um mix, um podcast, um audiolivro. A que você ouve até o fim começa do início na próxima vez, assim como a que você volta ao começo
settings-playback-resume-minutes = Longa significa pelo menos
    .description = Faixas mais curtas sempre começam do início
settings-playback-live-buffer = Buffer do ao vivo
    .description = Quanto dá para voltar em uma estação. A conexão continua aberta enquanto a estação está pausada e segue enchendo o buffer, então ao tocar de novo continua de onde você parou em vez do ao vivo. Doze horas é o infinito prático: nada que você deixe tocando de uma vez chega a dar a volta nele.
settings-playback-live-buffer-memory = Cerca de { $low } a 128 kbps, { $high } a 320 kbps.
settings-playback-live-buffer-playing = Estação tocando: cerca de { $size }.
settings-playback-live-buffer-cap = O buffer para em { $cap } por mais longo que seja o ajuste: um décimo da memória desta máquina.
settings-playback-read-ahead = Carregar as faixas na memória
    .description = Lê cada faixa na memória quando ela começa, e a próxima antes da vez dela, para que uma pasta lenta ou de rede não corte a reprodução. Usa mais ou menos a memória de duas faixas.
settings-playback-read-ahead-network = Em pastas de rede
settings-playback-read-ahead-always = Sempre
settings-playback-read-ahead-never = Nunca
settings-playback-capture-album = Álbum das capturas
    .description = O que a tag de álbum de uma música salva diz. Em branco não grava nenhum, o que deixa nomes de estação fora das suas visões por álbum. %station% coloca a estação ali, e uma palavra como Radio ou Singles guarda as músicas numa prateleira própria. A estação e a URL do fluxo sempre vão no comentário.
settings-playback-capture-buffer-title = O buffer do ao vivo é mais curto que a maioria das músicas
settings-playback-capture-buffer-note = Está em { $buffer }, e uma música só é salva se ainda couber inteira no buffer quando termina. { $default } cobre quase tudo que uma estação toca.
settings-playback-capture-album-placeholder = Deixar em branco
settings-playback-capture-choose = Escolher pasta...
settings-playback-capture-enable = Salvar músicas de fontes em streaming
    .description = Grava na pasta de capturas cada música que um stream toca do início ao fim, do jeito que veio, com as tags da estação e a capa ao lado quando alguma é encontrada
settings-playback-capture-caveat = Os limites entre as músicas vêm dos títulos que a estação anuncia, e eles ficam alguns segundos defasados do áudio, então uma captura pode carregar o fim da música anterior. Uma música mais longa que o buffer ao vivo nunca é salva, então um podcast ou um mix continua no ar.
settings-playback-capture-folder = Pasta de capturas
settings-playback-capture-library = Adicionar à biblioteca
    .description = Torna a pasta de captura uma fonte da biblioteca, para que as músicas salvas apareçam com o resto. Desligado as tira da biblioteca, não do disco.
settings-playback-capture-library-held = Já está na biblioteca por { $source }
settings-playback-capture-pattern = Nomes das capturas
    .description = Como uma música salva é nomeada dentro da pasta de capturas. Uma / cria uma pasta, então o padrão arquiva uma noite de rádio por estação em vez de empilhar tudo. A extensão vem do stream.
settings-playback-capture-pattern-date = %date% é o dia em que a música foi salva, como 2026-09-18.
settings-playback-capture-pattern-preview = Prévia: { $name }
settings-playback-capture-pattern-station = %station% é o nome da estação, e %album% diz a mesma coisa.
settings-playback-capture-pattern-source = %source% é o tipo de fonte de onde vem a transmissão, então um tipo novo vai para uma pasta própria.
settings-playback-section-capture = Captura
settings-playback-play-order = Ordem de reprodução
    .description = Como as faixas já enfileiradas ficam arrumadas enquanto o embaralhar está ligado. O botão de embaralhar do transporte liga e desliga; isto é o que ele faz depois de ligado. As faixas que você põe na fila ficam na frente, na ordem em que as pôs
settings-playback-rating-scale = Escala de avaliação
    .description = Estrelas para cliques rápidos, meias estrelas para um passo intermediário, 0-10 em meios passos para notas de resenha mais finas
settings-playback-rating-scale-half-stars = Meias estrelas
settings-playback-rating-scale-numeric = 0-10
settings-playback-rating-scale-stars = Estrelas
settings-playback-restore-last-session = Restaurar a última sessão
    .description = Iniciar com a fila como você deixou, pausada na faixa que estava tocando e no ponto onde parou. Faixas enfileiradas fora das pastas da sua biblioteca não podem ser restauradas e caem da ordem
settings-playback-section-queue = Fila
settings-playback-section-transitions = Transições
settings-playback-section-notifications = Notificações
settings-playback-section-streaming = Streaming
settings-playback-section-files = Arquivos
settings-playback-section-ratings = Avaliações
settings-playback-section-stepping = Avanço em passos
settings-playback-step = Tamanho do passo
    .description = O quanto um toque em uma tecla de passo move o cursor de reprodução
settings-playback-step-preview = Prévia do passo
    .description = Por quanto tempo um passo toca enquanto pausado, para você ouvir onde caiu
settings-playback-speed = Velocidade
    .description = A que velocidade a fila toca. Uma estação sempre toca na velocidade normal
settings-playback-keep-pitch = Manter o tom
    .description = Toca mais rápido ou mais devagar no tom em que a faixa foi gravada. Desligado, o tom acompanha a velocidade: mais rápido soa mais agudo e mais devagar, mais grave
settings-playback-pitch = Tom
    .description = Sobe ou desce o tom em semitons, até uma oitava para cada lado, sem mudar a velocidade. Com Manter o tom desligado, soma-se à mudança que a velocidade faz
settings-playback-shuffle-random = Aleatória
    .description = O embaralhar que todo mundo quer dizer com a palavra. O que vem toca em nenhuma ordem específica
settings-playback-shuffle-similar = Similar
    .description = O mais próximo primeiro, pelo som: o que vem é ordenado por quanto se parece com a faixa que tocava quando você ligou, e reordenado a cada pulo. As faixas de um plugin continuam vindo do rádio dele. Precisa da biblioteca descrita na página Biblioteca, ou de um plugin com rádio
settings-playback-shuffle-albums = Álbuns
    .description = Álbuns sem ordem definida, cada um tocado inteiro na ordem das suas faixas. O álbum que está tocando termina primeiro, e uma fila que se esgota é reabastecida um álbum inteiro por vez
settings-playback-unrated-dots = Pontos para o não avaliado
    .description = Marcar as estrelas vazias com um ponto fraco em vez de deixá-las em branco

## Settings: plugins
settings-plugins-enable = Ativar plugins
    .description = Deixa rodar os plugins da pasta de plugins. Cada um continua com seu próprio botão abaixo e roda numa sandbox, a menos que a linha dele diga que está fora da sandbox ou sem sandbox neste sistema
settings-plugins-intro = Um plugin é um arquivo .roxp na pasta de plugins, ou uma pasta enquanto você o escreve. Nada nele roda até você ligá-lo, e um que muda no disco se desliga até você ligá-lo de novo
settings-plugins-install = Instalar
settings-plugins-reveal = Mostrar pasta
settings-plugins-guide = Guia de plugins
settings-plugins-empty = Nenhum plugin ainda. Instale um ou coloque um .roxp na pasta de plugins
settings-plugins-installed = { $name } instalado
settings-plugins-standing-missing = Ausente
settings-plugins-standing-failed = Falhou
settings-plugins-standing-changed = Alterado no disco
settings-plugins-standing-stopped = Parado após falhas repetidas
settings-plugins-standing-needs = Precisa de { $programs }
settings-plugins-failed-title = Este plugin não consegue rodar
settings-plugins-sync-failed = A última sincronização falhou
settings-plugins-untranslated-title = Algumas das traduções dele foram deixadas de fora
settings-plugins-scrobble = Fazer scrobble
    .description = Envia o que este plugin toca para os seus serviços de scrobble. Oferecido porque o plugin pede
settings-plugins-favourites = Sincronizar favoritos
    .description = Um coração numa faixa de um plugin também a favorita no serviço do plugin, se o plugin oferecer isso. Corações de antes de ativar ficam como estão e aparecem preenchidos pela metade até você clicar neles
settings-plugins-lookup = Procurar músicas com
    .description = O plugin que toca as músicas que sua biblioteca só conhece pelo nome, como as reproduções importadas de um serviço de scrobble. Escolher um em Tocar de também define isto
settings-plugins-lookup-ask = Perguntar
settings-plugins-lyrics = Letras
settings-plugins-lyrics-own = Pede a este plugin as letras das faixas dele antes dos provedores de letras. Oferecido porque o plugin as fornece
settings-plugins-lyrics-library = Inclui as letras deste plugin quando o rox busca letras para qualquer faixa. Oferecido porque o plugin as fornece
settings-plugins-lyrics-both = Pede primeiro a este plugin as letras das faixas dele, e inclui as letras dele quando o rox busca as de qualquer outra. Oferecido porque o plugin as fornece
settings-plugins-metadata = Consulta de tags
    .description = Inclui as correspondências deste plugin quando você consulta as tags de uma faixa. Oferecido porque o plugin as fornece
settings-plugins-artist = Informações do artista
    .description = Pergunta primeiro a este plugin sobre um artista, e deixa os provedores de artistas completarem o que faltar. Oferecido porque o plugin as fornece
settings-plugins-domain-lyrics = letras
settings-plugins-domain-metadata = consulta de tags
settings-plugins-domain-artist = informações de artistas
settings-plugins-developer = Modo desenvolvedor: até você fechar o rox, uma mudança na pasta deste plugin é aprovada sozinha e o reinicia. Uma mudança no manifesto ainda o desliga
settings-plugins-pack = Empacotar num .roxp para compartilhar
settings-plugins-packed = Empacotado em { $path }
settings-plugins-install-failed = Não foi possível instalar { $file }
settings-plugins-pack-failed = Não foi possível empacotar { $name }
settings-plugins-pack-renderer = Empacotar num .roxr para compartilhar
package-wrong-file-plugin = Isto é um plugin. Um plugin é distribuído como um arquivo .roxp com um manifesto plugin.json.
package-wrong-file-renderer = Isto é um renderizador. Um renderizador é distribuído como um arquivo .roxr com um manifesto renderer.json.
package-wrong-folder-plugin = Isto é um plugin. A pasta dele vai na pasta de plugins e contém um manifesto plugin.json.
package-wrong-folder-renderer = Isto é um renderizador. A pasta dele vai na pasta de renderizadores e contém um manifesto renderer.json.
package-wrong-place-plugin = Isto é um plugin. O arquivo .roxp dele vai na pasta de plugins.
package-wrong-place-renderer = Isto é um renderizador. O arquivo .roxr dele vai na pasta de renderizadores.
plugin-error-unreadable = Não foi possível ler { $file }: { $reason }
plugin-error-not-plain = { $file } não é um arquivo comum
plugin-error-too-large = { $file } tem mais de { $max } bytes
plugin-error-json = { $file } não é um JSON válido: { $detail }
plugin-error-not-utf8 = { $file } não é texto UTF-8
plugin-error-bad-id = { $kind ->
    [renderer] { $file }: "{ $id }" não é um id de renderizador válido
   *[plugin] { $file }: "{ $id }" não é um id de plugin válido
}
plugin-error-api = { $file } pede a API { $api }, e este rox aceita de { $min } a { $max }
plugin-error-rule = O manifesto viola uma regra: { $detail }
plugin-error-no-interpreter = O interpretador { $interpreter } não foi encontrado
plugin-error-no-build = Não há uma build para { $platform }
plugin-error-entry-leaves = O caminho de entrada "{ $path }" sai da pasta do plugin
plugin-error-icon-leaves = O caminho do ícone "{ $path }" sai da pasta do plugin
plugin-error-entry-missing = O arquivo de entrada { $path } está faltando
plugin-error-icon-missing = O ícone { $path } está faltando
plugin-error-icon-not-svg = O ícone { $path } não é um arquivo .svg
plugin-error-icon-too-large = O ícone { $path } tem mais de { $kib } KiB
plugin-error-icon-unreadable = Não foi possível ler o ícone { $path }: { $reason }
plugin-error-icon-embeds-image = O ícone { $path } incorpora uma imagem, o que um ícone não pode fazer
plugin-error-action-icon = Ação { $action }: { $reason }
plugin-error-package-symlink = O pacote é um link simbólico
plugin-error-folder-symlink = A pasta é um link simbólico
plugin-error-held-folder = { $kind ->
    [renderer] A pasta { $holder } já contém o renderizador { $id }
   *[plugin] A pasta { $holder } já contém o plugin { $id }
}
plugin-error-held-package = { $kind ->
    [renderer] { $holder } já contém o renderizador { $id }
   *[plugin] { $holder } já contém o plugin { $id }
}
plugin-error-folder-named = { $kind ->
    [renderer] A pasta se chama { $folder }, mas contém o renderizador { $id }
   *[plugin] A pasta se chama { $folder }, mas contém o plugin { $id }
}
plugin-error-reserved = A pasta contém { $name }/, um nome reservado para assinaturas
plugin-error-hash = Não foi possível ler a pasta para conferi-la: { $detail }
plugin-error-not-a-package = Não é um arquivo .roxp nem .roxr
plugin-error-not-readable = Não é um pacote que o rox consiga ler
plugin-error-no-manifest = O pacote não contém { $file }
plugin-error-not-at-top = { $file } tem que ficar na raiz do pacote, não dentro de { $folder }/
plugin-error-archive = Não foi possível abrir o pacote: { $detail }
previews-from = Capturas de { $name }
previews-thumb-tip = Capturas de { $name }. Clique para ver maiores
previews-window-title = Capturas: { $name }
previews-count = { $at } de { $count }
previews-previous = Anterior
previews-next = Próxima
previews-close = Fechar
previews-failed = Não é possível mostrar esta captura. O motivo está na janela do console
previews-packed = Empacotado em { $path }, com { $count ->
    [one] uma captura
   *[other] { $count } capturas
} ({ $size })
previews-export-title = Exportar "{ $name }"
previews-export-title-unnamed = Exportar este espaço de trabalho
previews-export-body = Uma captura pode ir no arquivo, para quem abrir ver o visual antes de aplicar. Ela mostra a janela principal como está agora.
previews-export-capture = Exportar com uma captura
previews-export-plain = Exportar sem
previews-export-both = Uma em cada tema
previews-export-caption-light = Legenda clara
previews-export-caption-dark = Legenda escura
previews-export-caption-placeholder = Uma linha mostrada sob a imagem
previews-export-failed = Não foi possível capturar a janela
previews-exported = { $name } exportado com { $count ->
    [one] uma captura
   *[other] { $count } capturas
}
settings-plugins-synced = Coleções sincronizadas
settings-plugins-synced-none = Nada sincronizado ainda. Ligue a sincronização de uma coleção no navegador da fonte do plugin
settings-plugins-sync-now = Sincronizar agora
settings-plugins-library = Na biblioteca
settings-plugins-library-all = Todas as faixas dele
settings-plugins-library-saved = Adicionadas uma a uma
settings-plugins-show-in-library = Mostrar na biblioteca
settings-plugins-card-title = Ligar "{ $name }"?
settings-plugins-card-purpose-renderer = Desenha num painel Renderizador, num alvo de renderização num canvas ou no fundo.
settings-plugins-card-listed-as = listado como "{ $label }"
settings-plugins-card-description = Descrição do autor
package-card-from-author = Do autor
settings-plugins-card-not-sandboxed = Sem sandbox: roda com as suas permissões e pode ler e alterar os seus arquivos, usar a rede e alcançar a sua área de trabalho e os seus outros programas.
settings-plugins-card-sandboxed = Numa sandbox: não pode ler os seus arquivos nem usar a rede.
settings-plugins-card-sandboxed-network = Numa sandbox: não pode ler os seus arquivos. Pode alcançar qualquer computador da rede.
settings-plugins-card-sandboxed-hosts = Numa sandbox: não pode ler os seus arquivos e só alcança os endereços listados abaixo.
settings-plugins-card-sandboxed-folders = Numa sandbox: não pode usar a rede e só lê as pastas listadas abaixo.
settings-plugins-card-sandboxed-folders-hosts = Numa sandbox: só lê as pastas e só alcança os endereços listados abaixo.
settings-plugins-card-sandboxed-folders-network = Numa sandbox: só lê as pastas listadas abaixo. Pode alcançar qualquer computador da rede.
settings-plugins-card-sandboxed-uses = Pode usar a placa de vídeo e uma pasta de cache própria.
settings-plugins-card-sandboxed-uses-plugin = Pode guardar arquivos numa pasta de dados própria.
settings-plugins-card-unconfined = O manifesto dele pede para rodar fora da sandbox.
settings-plugins-card-host = O rox não tem sandbox para renderizadores neste sistema.
settings-plugins-card-host-plugin = O rox não tem sandbox para plugins neste sistema.
settings-plugins-card-no-sandbox-kernel = O rox não consegue colocá-lo numa sandbox neste sistema: o kernel não tem Landlock.
settings-plugins-card-no-sandbox-off = O rox não consegue colocá-lo numa sandbox neste sistema: o Landlock está desligado no kernel.
settings-plugins-card-no-sandbox-seccomp = O rox não consegue colocá-lo numa sandbox neste sistema: o kernel não consegue filtrar o que um programa pede a ele.
settings-plugins-card-no-sandbox-failed = O rox não conseguiu colocá-lo numa sandbox: { $error }. Até você fechar o rox, ativá-lo faz ele rodar assim.
settings-plugins-card-asks = Ele pede
settings-plugins-card-ask-network = A rede
settings-plugins-card-ask-network-note = Qualquer computador, na internet, na sua rede local ou este. A sua área de trabalho e o barramento de sessão dela continuam fora de alcance.
settings-plugins-card-ask-library = As pastas da sua biblioteca
settings-plugins-card-ask-folders = As suas pastas: { $folders }
settings-plugins-card-ask-read-note = Só leitura: não pode alterá-las.
settings-plugins-card-ask-interpreter = O interpretador dele, fora das pastas do sistema
settings-plugins-card-ask-interpreter-note = Para ler e executar: { $paths }
settings-plugins-card-gaps = O kernel deste sistema não consegue impedi-lo de
settings-plugins-card-gap-signals = Enviar sinais ao rox e aos seus outros programas
settings-plugins-card-gap-truncate = Esvaziar arquivos que você pode alterar
settings-plugins-card-gets = Ele terá acesso a
settings-plugins-card-gets-loose = Do rox, ele também recebe
settings-plugins-card-gets-signals = Os sinais da música e a posição de reprodução
settings-plugins-card-gets-pointer = O seu ponteiro, enquanto está sobre a imagem dele: movimentos, cliques e rolagens
settings-plugins-card-gets-wanted = Sinais que ele pede ao rox para tirar da música
settings-plugins-card-gets-wanted-note = Medidas como os graves, o nível ou um bumbo. O rox oferece adicionar os que você não tem e não adiciona nada sem você concordar.
settings-plugins-card-gets-wanted-count = { $count ->
    [one] { $count } sinal
   *[other] { $count } sinais
}
settings-plugins-card-gets-palette = As cores do seu tema
settings-plugins-card-gets-palette-note = Elas seguem a capa enquanto o tema da música está ligado.
settings-plugins-card-gets-cover = A capa da faixa que está tocando
settings-plugins-card-gets-spectrum = O espectro da música e o andamento da faixa que está tocando
settings-plugins-card-gets-spectrum-note = O quão alta cada frequência está, nunca o som em si. O andamento vem das tags da faixa ou da própria análise do rox.
settings-plugins-card-gets-tags = As tags da faixa que está tocando
settings-plugins-card-gets-tags-note = Título, artista, álbum, artista do álbum, gênero, data, números de faixa e de disco, e duração.
settings-plugins-card-adds = O que ele adiciona ao rox
settings-plugins-card-adds-source = Uma fonte para navegar e tocar
settings-plugins-card-adds-source-note = { $label }: o rox navega, busca, sincroniza e toca por meio do plugin.
settings-plugins-card-adds-scrobbles = Scrobble do que ele toca
settings-plugins-card-adds-scrobbles-note = Para os seus serviços de scrobble, enquanto Fazer scrobble estiver ligado para ele.
settings-plugins-card-adds-lyrics = Letras para as faixas dele
settings-plugins-card-adds-lyrics-note = O rox só pede quando você as ativa.
settings-plugins-card-adds-favourites = Favoritos no serviço dele
settings-plugins-card-adds-favourites-note = Um coração numa das faixas dele também a favorita lá, depois que você ativar Sincronizar favoritos.
settings-plugins-card-adds-ratings = Avaliações no serviço dele
settings-plugins-card-adds-ratings-note = As faixas dele mostram a avaliação que o serviço guarda, e uma avaliação que você der fica salva lá.
settings-plugins-card-adds-plays = Reproduções no serviço dele
settings-plugins-card-adds-plays-note = Ele fica sabendo quando uma das faixas dele começa e quando conta como reprodução, enquanto Fazer scrobble estiver ligado para ele.
settings-plugins-card-adds-play-counts = Contagens de reprodução do serviço dele
settings-plugins-card-adds-play-counts-note = As faixas dele mostram quantas vezes o serviço as tocou e quando foi a última, no lugar do que o rox contou. O histórico e as estatísticas mantêm as reproduções do rox.
settings-plugins-card-adds-playlists = Playlists no serviço dele
settings-plugins-card-adds-playlists-note-read-only = As playlists do serviço dele aparecem em Playlists para tocar. O rox não as altera.
settings-plugins-card-adds-playlists-note = As playlists do serviço dele aparecem em Playlists, e estas alterações feitas no rox chegam lá: { $edits }
settings-plugins-card-playlists-create = criar playlists
settings-plugins-card-playlists-rename = renomear
settings-plugins-card-playlists-items = alterar as faixas
settings-plugins-card-playlists-delete = excluir
settings-plugins-card-adds-actions = Itens nos menus do rox
settings-plugins-card-adds-panels = Painéis em Adicionar painel
settings-plugins-card-adds-panels-note = { $panels }, feitos com os painéis do rox
settings-plugins-card-panel-runs = Comandos que { $panel } pode executar
settings-plugins-card-adds-providers = Para qualquer faixa da sua biblioteca: { $domains }
settings-plugins-card-adds-providers-note = O rox só pergunta depois que você ativa cada um.
settings-plugins-card-programs = Programas que ele usa
settings-plugins-card-program-found = Encontrado neste computador
settings-plugins-card-program-missing = Não está no PATH deste computador
settings-plugins-card-starts-as = Inicia assim
settings-plugins-card-grant-signals = Sinais da música
settings-plugins-card-grant-pointer = Ponteiro
settings-plugins-card-grant-wanted = Sinais a tirar da música
settings-plugins-card-grant-palette = Cores do tema
settings-plugins-card-grant-cover = Capa
settings-plugins-card-grant-spectrum = Espectro e andamento
settings-plugins-card-grant-tags = Tags da faixa
settings-plugins-card-grant-network = Rede
settings-plugins-card-grant-library = Pastas da biblioteca
settings-plugins-card-grant-folders = As suas pastas
settings-plugins-card-changed = Alterado desde a última vez que você o ligou
settings-plugins-card-unchanged = O manifesto não mudou. Arquivos do plugin mudaram.
settings-plugins-change-entry = Inicia de outro jeito
settings-plugins-switch-on = Ligar
settings-plugins-remove-title = Remover "{ $name }"?
settings-plugins-remove-body = Suas faixas, coleções sincronizadas e configurações vão embora, e ele é desligado. Ele continua instalado e listado aqui.
settings-plugins-remove-body-missing = Suas faixas, coleções sincronizadas e configurações vão embora. Ele já não está na pasta de plugins, então não volta a aparecer aqui.
settings-plugins-remove-tip = Remover as faixas e configurações dele e desligá-lo
settings-plugins-remove-missing-tip = Remover as faixas e configurações dele
settings-plugins-uninstall = Desinstalar
settings-plugins-uninstall-tip = Desinstalar e mover os arquivos dele para a lixeira do sistema
settings-plugins-uninstall-title = Desinstalar "{ $name }"?
settings-plugins-uninstall-body = Suas faixas, coleções sincronizadas e configurações vão embora, e a pasta dele vai para a lixeira do sistema.
settings-plugins-uninstall-package-body = Suas faixas, coleções sincronizadas e configurações vão embora, e o arquivo .roxp dele vai para a lixeira do sistema.
settings-plugins-uninstall-data = Os arquivos que ele salvou ficam em { $path }.
settings-plugins-uninstall-failed = Não deu para mover os arquivos dele para a lixeira, então ele continua instalado
settings-plugins-renderers-intro = Um renderizador é um arquivo .roxr na pasta de renderizadores, ou uma pasta enquanto você o escreve. Ele desenha num painel Renderizador, num alvo de renderização ou no fundo. Nada dele roda até você ligá-lo, e então só enquanto está na tela
settings-plugins-renderers-empty = Nenhum renderizador ainda. Instale um .roxr ou coloque a pasta de um renderizador na pasta de renderizadores
settings-plugins-renderers-guide = Guia de renderizadores
settings-plugins-card-unchanged-renderer = O manifesto não mudou. Arquivos do renderizador mudaram.
settings-plugins-card-sandbox-changed = O que o rox consegue garantir neste sistema mudou desde a última vez que você o ativou.
settings-plugins-card-interpreter-moved = O interpretador dele está em outro caminho do que da última vez que você o ativou.
settings-plugins-card-kind-renderer = Renderizador
settings-plugins-card-kind-plugin = Plugin
settings-plugins-card-kind-plugin-roles = Plugin: { $roles }
settings-plugins-card-role-source = Fonte
settings-plugins-card-role-panels = Painéis
settings-plugins-card-role-providers = Provedores
settings-plugins-card-more = Mais
settings-plugins-card-less = Menos
settings-plugins-card-mark-new = Novo
settings-plugins-card-mark-removed = Removido
settings-plugins-card-mark-changed = Alterado
settings-plugins-card-why-manifest = O manifesto dele mudou, mas não em nada que ele pede: a descrição, a versão ou outro detalhe.
settings-plugins-change-capability = Capacidade: { $name }
settings-plugins-change-program-item = Programa: { $program }
settings-plugins-change-scrobble = Fazer scrobble do que toca
settings-plugins-change-action = Ação: { $label }
settings-plugins-change-offers = Oferece { $domain } para a sua biblioteca
settings-plugins-change-unconfined = Rodar fora da sandbox
settings-plugins-folder-music = Músicas
settings-plugins-folder-pictures = Imagens
settings-plugins-folder-videos = Vídeos
settings-plugins-folder-documents = Documentos
settings-plugins-folder-downloads = Downloads
settings-plugins-tier-unconfined = Fora da sandbox
settings-plugins-tier-sandboxed = Numa sandbox
settings-plugins-tier-sandboxed-asks = Numa sandbox, pede { $what }
settings-plugins-tier-not-here = Sem sandbox neste sistema
settings-plugins-tier-asks = Pede { $what }
settings-plugins-tier-network = a rede
settings-plugins-tier-library = a sua biblioteca
settings-plugins-standing-sandbox-changed = Desligado: a sandbox mudou
settings-plugins-card-ask-hosts = { $count ->
    [one] Acesso à rede só para este endereço
   *[other] Acesso à rede só para estes endereços
}
settings-plugins-card-hosts-count = { $count ->
    [one] { $count } endereço
   *[other] { $count } endereços
}
settings-plugins-card-host-line = { $host }: { $about }
settings-plugins-card-host-wildcard = qualquer endereço como nome.{ $parent }
settings-plugins-card-host-private = um computador da sua própria rede
settings-plugins-card-host-plain = HTTP simples, sem criptografia
settings-plugins-card-gap-hosts = Alcançar endereços que ele não lista: este sistema não consegue dar a ele uma rede própria
settings-plugins-card-gap-store = Ler tudo em /nix/store, incluindo os dotfiles que o Home Manager guarda lá: o rox não conseguiu perguntar ao Nix quais programas estão instalados
settings-plugins-card-gaps-windows = O Windows não consegue impedi-lo de
settings-plugins-card-gaps-system = Este sistema não consegue impedi-lo de
settings-plugins-card-gap-registry-windows = Ler o registro, onde o Windows e os seus programas guardam as configurações
settings-plugins-card-gap-drives-windows = Ler e alterar qualquer coisa numa unidade formatada em FAT ou exFAT, como muitos pendrives e cartões de memória
settings-plugins-card-ask-network-note-windows = Qualquer computador na internet ou na sua rede local. Os programas deste computador e a sua área de trabalho continuam fora de alcance.
settings-plugins-card-no-sandbox-permissions-windows = O rox não consegue colocá-lo numa sandbox neste sistema: a pasta de dados do rox está numa unidade que não guarda permissões, como FAT ou exFAT.
settings-plugins-card-no-sandbox-network-drive-windows = O rox não consegue colocá-lo numa sandbox neste sistema: a pasta de dados do rox está numa unidade de rede.
settings-plugins-card-ask-picked = Uma pasta que você escolhe nas configurações dele
settings-plugins-card-ask-picked-note = { $fields }. Só leitura: ele não pode mudar a pasta. Escolher outra na página de Plugins o reinicia com ela.
settings-plugins-card-grant-hosts = Endereços que ele alcança
settings-plugins-card-grant-picked = Uma pasta que você escolhe
settings-plugins-card-now-sandboxed = Agora roda numa sandbox. Você o ativou quando os plugins rodavam com as suas permissões.
settings-plugins-tier-hosts = { $count ->
    [one] um endereço
   *[other] { $count } endereços
}
settings-plugins-tier-picked = uma pasta que você escolhe
settings-plugins-card-sends-listed = O que ele poderia enviar para lá: { $what }.
settings-plugins-card-sends-any = O que ele poderia enviar para qualquer computador: { $what }.
settings-plugins-card-sends-join = {"; "}
settings-plugins-card-sends-library = o que há nas pastas da sua biblioteca
settings-plugins-card-sends-folders = { $count ->
    [one] o que há na sua pasta { $folders }
   *[other] o que há nas suas pastas { $folders }
}
settings-plugins-card-sends-picked = o que há na pasta que você escolhe nas configurações dele
settings-plugins-card-sends-settings = o que você define nas configurações dele na página de Plugins
settings-plugins-card-sends-settings-secret = o que você define nas configurações dele na página de Plugins, incluindo as senhas que você digita ali
settings-plugins-card-sends-browsing = o que você abre, busca, toca e guarda em { $name }
settings-plugins-card-sends-unknown = o artista e o título das músicas que não estão na sua biblioteca e que o rox procura em { $name }
settings-plugins-card-sends-action-params = o que você preenche ao usar os itens de menu que ele adiciona
settings-plugins-card-sends-lyrics = o artista, o título, o álbum e a duração das faixas cuja letra o rox busca, enquanto a chave Letras dele estiver ligada
settings-plugins-card-sends-tags = o artista, o título, o álbum e a duração das faixas cujas tags você consulta, enquanto a chave Consulta de tags dele estiver ligada
settings-plugins-card-sends-artists = os artistas que um painel de biografia mostra, enquanto a chave Informações do artista dele estiver ligada
settings-plugins-card-sends-cover = a capa da faixa que está tocando
settings-plugins-card-sends-signals = os sinais da música e a posição de reprodução
settings-plugins-card-sends-spectrum = o espectro da música e o andamento da faixa que está tocando
settings-plugins-card-sends-playing-tags = as tags da faixa que está tocando
settings-plugins-card-sends-palette = as cores do seu tema
settings-plugins-card-sends-pointer = o seu ponteiro sobre a imagem dele
settings-plugins-card-sends-paths = os caminhos das pastas dele, que podem mostrar o seu nome de usuário
settings-plugins-refused-title = Ele tentou alcançar endereços que não tem permissão
settings-plugins-refused-undeclared = { $target }: o manifesto dele não o lista
settings-plugins-refused-not-plain = { $target }: listado para HTTPS, pedido por HTTP simples
settings-plugins-refused-private = { $target }: leva a um computador da sua própria rede
settings-plugins-refused-special = { $target }: leva a este computador ou a um endereço reservado
settings-plugins-refused-unresolved = { $target }: o nome não resolve
settings-plugins-picked-granted = A sandbox deixa ele ler { $path }, e nada ao lado.
settings-plugins-picked-unset = Nenhuma pasta escolhida, então ele não lê nenhuma.
settings-plugins-picked-relative = Não concedida: escreva o caminho completo da pasta.
settings-plugins-picked-missing = Não concedida: não há pasta nesse caminho.
settings-plugins-picked-too-wide = Não concedida: é a sua pasta pessoal, uma pasta acima dela ou os dados do rox.
settings-plugins-renderers-unsandboxed-platform = Aqui os renderizadores rodam como programas com as suas permissões: o rox não tem sandbox para eles neste sistema.
settings-plugins-renderers-unsandboxed-kernel = Aqui os renderizadores rodam como programas com as suas permissões: a sandbox do rox precisa do Landlock, e este kernel não tem.
settings-plugins-renderers-unsandboxed-off = Aqui os renderizadores rodam como programas com as suas permissões: a sandbox do rox precisa do Landlock, e ele está desativado no kernel.
settings-plugins-renderers-unsandboxed-seccomp = Aqui os renderizadores rodam como programas com as suas permissões: a sandbox do rox precisa de um kernel que filtre o que um programa pede a ele, e este não consegue.
settings-plugins-renderers-unsandboxed-failed = Os renderizadores rodam como programas com as suas permissões até você fechar o rox: ele não conseguiu montar a sandbox. { $error }
settings-plugins-renderers-unsandboxed-permissions-windows = Aqui os renderizadores rodam como programas com as suas permissões: a pasta de dados do rox está numa unidade que não guarda permissões, como FAT ou exFAT.
settings-plugins-renderers-unsandboxed-network-drive-windows = Aqui os renderizadores rodam como programas com as suas permissões: a pasta de dados do rox está numa unidade de rede.
settings-plugins-renderer-failed-title = Este renderizador não consegue rodar
settings-plugins-renderer-developer = Modo desenvolvedor: até você fechar o rox, uma mudança na pasta deste renderizador é aprovada sozinha. Uma mudança no manifesto ainda o desliga
settings-plugins-remove-renderer-body-missing = As configurações dele vão embora. Ele já não está na pasta de renderizadores, então não volta a aparecer aqui.
settings-plugins-remove-renderer-missing-tip = Remover as configurações dele
settings-plugins-uninstall-renderer-body = As configurações e o cache dele vão embora, e a pasta dele vai para a lixeira do sistema. Os painéis e alvos de renderização que o usam não desenham nada.
settings-plugins-uninstall-renderer-package-body = As configurações e o cache dele vão embora, e o arquivo .roxr dele vai para a lixeira do sistema. Os painéis e alvos de renderização que o usam não desenham nada.

## Settings: providers
settings-providers-acoustid = AcoustID
    .description = Tirar uma impressão digital do áudio e perguntar ao acoustid.org de qual gravação se trata; o botão de identificar da comparação de metadados acha o lançamento de um arquivo com tags erradas demais para buscar
settings-providers-acoustid-key = Chave do AcoustID
settings-providers-acoustid-key-hint = Opcional; esta build já traz uma chave própria
settings-providers-acoustid-key-placeholder = Chave do aplicativo
settings-providers-artist = Last.fm
    .description = Buscar biografias, estatísticas e artistas parecidos para o painel de biografia, com um retrato do Deezer; tudo fica na pasta de dados e é lido offline depois
settings-providers-deezer = Deezer
    .description = Buscar capas no Deezer, até 1000 pixels
settings-providers-itunes = iTunes
    .description = Buscar capas no iTunes; a busca do editor de capas mostra os resultados para escolher antes de aplicar
settings-providers-lastfm-art = Last.fm
    .description = Buscar capas no Last.fm
settings-providers-suggest-covers = Sugerir capas que faltam
    .description = Ligado, o rox acessa a internet durante a reprodução: quando um painel Capa mostra uma faixa cujo álbum não tem capa, ele envia o artista e o título do álbum aos serviços acima e mostra esmaecida a correspondência mais próxima. Nada é salvo até você confirmar. Desligado, o painel só busca quando você pede
settings-providers-lrclib = LRCLIB
    .description = Buscar letras que faltam no lrclib.net, sincronizadas quando existirem
settings-providers-lyrics-intro = As letras só são buscadas online quando você pede, a menos que "Buscar quando uma faixa começa" esteja ligado
settings-providers-lyrics-on-start = Buscar quando uma faixa começa
    .description = Ligado, o rox acessa a internet durante a reprodução: sempre que uma faixa sem letra começa, ele busca a letra e salva uma correspondência segura, mesmo sem um painel de letras aberto. Desligado, tocar música nunca busca letras
settings-providers-musicbrainz = MusicBrainz
    .description = Consultar tags no musicbrainz.org; a busca do painel de metadados mostra os resultados para confirmar campo por campo antes de escrever
settings-providers-save-lyrics = Salvar letras buscadas
    .description = Onde uma letra buscada vai parar: na pasta de dados do próprio rox, mantendo a biblioteca limpa, num .lrc ao lado da faixa, ou na tag incorporada
settings-providers-save-lyrics-data-folder = Pasta de dados
settings-providers-save-lyrics-sidecar = Arquivo ao lado
settings-providers-save-lyrics-tag = Tag
settings-providers-section-artist = Artista
settings-providers-section-cover-art = Capas
settings-providers-section-lyrics = Letras
settings-providers-section-metadata = Metadados

## Settings: shader
settings-shader-backdrop-all-windows = Todas as janelas
    .description = Sombrear o fundo de todas as janelas: configurações, editores, diálogos, painéis destacados. Desligado, fica só nas janelas do espaço de trabalho
settings-shader-backdrop-enabled = Shader de fundo
    .description = Rodar um shader WGSL reativo à música sobre o fundo com a capa do álbum, abaixo de todos os painéis. Faz parte do espaço de trabalho, então viaja junto com o visual
settings-shader-backdrop-fallback-name = Fundo
settings-shader-backdrop-run-idle = Executar enquanto ocioso
    .description = Continuar desenhando com nada tocando. A animação fica parada de qualquer jeito
settings-shader-compile-error-title = Este shader não compilou
settings-shader-unread-title = Não foi possível ler o arquivo deste shader
settings-shader-eject-error-title = Não foi possível salvar este shader como arquivo
settings-shader-image-error-title = Não foi possível carregar uma imagem deste shader
settings-shader-unapproved-title = Este shader está aguardando aprovação
settings-shader-unapproved-note = Escolha { shader-edit-here } acima para ler o código. { workspace-dialog-approve-apply } no editor aprova e executa o shader.
settings-shader-legacy-note = Sem nada roteado, o conjunto preenche os slots na ordem dele: o primeiro sinal no slot 0, o segundo no slot 1, e assim por diante. A primeira rota que você adicionar assume o mapeamento inteiro.
settings-shader-overlay-enabled = Shader de overlay
    .description = Rodar um shader WGSL reativo à música sobre a janela inteira. Só são oferecidos shaders que deixam o aplicativo utilizável por baixo
settings-shader-scene-covers-window = Este shader é uma cena, então ele cobre a janela em vez de desenhar por cima. Veio de um pacote ou de uma configuração antiga; a lista acima só oferece shaders que deixam o aplicativo utilizável.
settings-shader-screen-all-windows = Todas as janelas
    .description = Sombrear as janelas filhas também: configurações, estatísticas, equalizador, painéis destacados. A contagem regressiva para reverter fica sem sombra de qualquer jeito
settings-shader-screen-fallback-name = Tela
settings-shader-screen-run-idle = Executar enquanto ocioso
    .description = Continuar desenhando com nada tocando. A animação fica parada de qualquer jeito. Um shader que lê o mouse segue o cursor com a música parada mesmo sem isto; ele só para uns dois segundos depois do ponteiro
settings-shader-section-backdrop = Shader de fundo
settings-shader-section-overlay = Shader de overlay
settings-shader-signals-block = Sinais
    .description = Qual sinal compartilhado cada um dos dezesseis slots do shader lê
settings-shader-slots-block = Slots
    .description = Cada slot como ele chega ao shader; os slots sem rota são controles ajustados na mão

## Settings: sources

settings-sources-section-stations = Estações de rádio
settings-sources-stations-find = Buscar estações...
settings-sources-stations-import = Importar estações...
settings-sources-stations-intro = Cole a URL de um stream e pressione Enter ou Adicionar. Uma estação sem nome mostra a URL
settings-sources-stations-name-placeholder = Nome (opcional)
settings-sources-stations-none = Nenhuma estação ainda
settings-sources-stations-url-placeholder = URL do fluxo

## Settings: storage
settings-storage-artist-images = Imagens de artistas
    .description = Retratos, banners e biografias buscados para as visualizações de artista (artists/); os que forem limpos são buscados de novo na próxima vez que uma visualização abrir
settings-storage-backups = Backups
    .description = Cópias das suas configurações e da sua biblioteca que o rox faz antes de uma atualização mudá-las (backup/), uma pasta para cada versão a partir da qual atualizou. Apague uma pasta quando não for mais voltar para aquela versão
settings-storage-catalog = Catálogo
    .description = O índice de faixas que as varreduras constroem: uma linha por faixa com as tags, os detalhes do arquivo e os trechos de cue, dentro de library.db
settings-storage-cover-thumbnails = Miniaturas de capas
    .description = Capas pequenas guardadas depois da primeira renderização (thumbs.db); as que forem limpas se refazem conforme entram na tela
settings-storage-listening-history = Histórico de audição
    .description = Toda reprodução de que a biblioteca tem registro, as próprias e o que uma importação do Last.fm trouxe. É o que alimenta a coluna de reproduções, a janela de estatísticas, o painel de histórico e qualquer playlist inteligente que ordene por reproduções
settings-storage-logs = Logs
    .description = O que cada execução escreve para relatórios de bug (logs/rox.log), rotacionado num limite de tamanho para nunca crescer demais
settings-storage-looks-layouts = Visuais e layouts
    .description = O visual que o aplicativo está usando (workspace.json), com seus espaços de trabalho salvos e os arquivos de shader exportados ao lado. Pequeno, e cada byte dele é algo que você montou
settings-storage-lyrics = Letras
    .description = Letras buscadas e editadas mantidas no armazenamento do próprio aplicativo (lyrics/), para que as pastas da biblioteca fiquem limpas
settings-storage-measured-tempos = Andamentos medidos
    .description = Os andamentos que o rox contou a partir do áudio, para faixas cujas tags não trazem nenhum; os números das próprias tags ficam intactos. Limpar devolve essas faixas à lista do Analisar o que falta na página Biblioteca, para que uma contagem de batidas melhorada possa substituir números escritos por uma passagem antiga
settings-storage-model-fallback-this = Este modelo
settings-storage-music-summary = { $tracks }, { $albums }, { $size }
settings-storage-model-weights = Pesos dos modelos
    .description = Os modelos baixados para a análise acústica (models/). A página Modelos de ML é onde eles são buscados e apagados, uma linha por modelo
settings-storage-ffmpeg = FFmpeg
    .description = O FFmpeg que o rox baixou para converter arquivos e reproduzir capas em vídeo (programs/)
settings-storage-models-empty = Modelos
    .description = Nada descreveu a biblioteca ainda. Ligar a análise acústica na página Biblioteca é o que preenche isto, e todo modelo que rodou ganha uma linha aqui
settings-storage-music-files = Arquivos de música
    .description = O que as pastas escaneadas guardam; os arquivos ficam onde estão
settings-storage-none = Nenhum
settings-storage-playlists-history = Playlists e histórico
    .description = Suas playlists e o que há nelas, o que você tocou, e as anotações de gênero da biblioteca. Tudo pequeno ao lado do resto do library.db
settings-storage-reclaimable = Espaço recuperável
    .description = Páginas dentro do library.db que as exclusões deixaram para trás. As escritas novas as preenchem de novo, então o arquivo para de crescer antes de começar a encolher
    .keywords = vacuum compactar reduzir banco de dados
settings-storage-section-acoustic = Descrições acústicas
settings-storage-section-app-data = Dados do aplicativo
settings-storage-section-caches = Caches
settings-storage-section-diagnostics = Diagnóstico
settings-storage-section-library = Biblioteca
settings-storage-section-tempo = Andamento
settings-storage-vectors = Vetores
    .description = O que cada descrição pesa dentro do library.db. Numa biblioteca por onde a passagem de análise já correu, isto é a maior parte do arquivo, alguns kilobytes por faixa contra algumas centenas de bytes de tags
settings-storage-waveforms = Formas de onda
    .description = A tira de picos de cada faixa, guardada depois da primeira reprodução; as que forem limpas são decodificadas de novo na próxima

## Settings: workspace
settings-workspace-apply-failed = Não foi possível aplicar { $name }
settings-workspace-assets-add-failed = Não foi possível adicionar { $file }
settings-workspace-assets-adding = Adicionando...
settings-workspace-assets-font-too-large = Esta fonte passa de { $size } MB, o máximo que o rox carrega
settings-workspace-assets-hint = Arquivos salvos e exportados com o espaço de trabalho. Os shaders leem suas imagens daqui, e uma fonte adicionada aqui entra na lista de fontes da página Aparência
settings-workspace-assets-kind-font = Fontes
settings-workspace-assets-kind-image = Imagens
settings-workspace-assets-reveal = Mostrar pasta
settings-workspace-assets-too-many-fonts = Este espaço de trabalho já tem tantas fontes quanto o rox carrega
settings-workspace-assets-unknown-kind = Um espaço de trabalho pode conter aqui imagens e fontes (TTF, OTF). Um SVG vai na seção Ícones, no lugar de um ícone embutido
settings-workspace-icons-doesnt-parse = { $file } não pode ser lido como SVG
settings-workspace-icons-embeds-image = { $file } incorpora uma imagem, e um ícone não pode conter uma
settings-workspace-icons-edit = Editar ícones
settings-workspace-icons-filter = Filtrar ícones
settings-workspace-icons-hint = Desenhe qualquer ícone embutido com um SVG seu. Salvar ou exportar o espaço de trabalho o inclui
settings-workspace-icons-none = Nenhum ícone corresponde
settings-workspace-icons-none-replaced = Nenhum ícone substituído
settings-workspace-icons-not-replaceable = { $name } não é um ícone que um espaço de trabalho pode substituir
settings-workspace-icons-not-svg = { $file } não é um arquivo .svg
settings-workspace-icons-off = Ícones do espaço de trabalho está desligado em Aparência. Fora desta página, o rox desenha os ícones embutidos
settings-workspace-icons-replace = Substituir
settings-workspace-icons-replaced = Substituídos
settings-workspace-icons-reset = Restaurar
settings-workspace-icons-too-large = { $file } tem mais de { $kib } KiB
settings-workspace-icons-unreadable = Não foi possível ler { $file }: { $reason }
settings-workspace-icons-unsaved = Não foi possível guardar { $file }: { $reason }
settings-workspace-card-author = Autor
settings-workspace-card-author-placeholder = Quem fez
settings-workspace-card-created = Criado em { $date }
settings-workspace-card-created-updated = Criado em { $created }, atualizado em { $updated }
settings-workspace-card-description = Descrição
settings-workspace-card-description-placeholder = Aonde o visual quer chegar
settings-workspace-card-empty = Este espaço de trabalho não tem cartão
settings-workspace-card-forked = Baseado em { $name }
settings-workspace-card-forked-by = Baseado em { $name } por { $author }
settings-workspace-card-hint = O cartão fica guardado no arquivo, então quem receber este visual o vê
settings-workspace-card-license = Licença
settings-workspace-card-license-placeholder = Os termos sob os quais você compartilha
settings-workspace-card-save = Salvar cartão
settings-workspace-card-updated = Atualizado em { $date }
settings-workspace-card-version = Versão
settings-workspace-card-version-placeholder = Sua própria versão, do jeito que você contar
settings-workspace-card-website = Site
settings-workspace-card-website-placeholder = Onde ele fica
settings-workspace-composition-closed = A janela do espaço de trabalho está fechada
settings-workspace-composition-hint = Passe o ponteiro sobre uma linha para destacá-la na janela.
composition-window-title = Composição
icons-window-title = Ícones
composition-convert-title = Converter em canvas
composition-convert-body = Coloca o layout desta janela sobre um canvas, como uma única grade ou com cada grupo de abas como um item próprio, para mover, redimensionar e empilhar entre imagens, texto, shaders e alvos de renderização. Os painéis ficam iguais até você começar a organizar.
composition-convert-undo = Não dá para desfazer. Para manter este layout como está, salve-o antes: Espaço de trabalho, depois Salvar layout.
composition-convert-button = Converter...
composition-convert-done = Esta janela já é um canvas, e os itens dela se organizam no Modo de design.
composition-convert-empty = Esta janela ainda não tem painéis, então não há nada para converter.
settings-workspace-empty = Nenhum espaço de trabalho ainda
settings-workspace-global-presets-empty = Nenhuma predefinição global ainda
settings-workspace-global-presets-hint = Predefinições de painel salvas como globais. Todos os espaços de trabalho as listam, e os shaders vão dentro delas
settings-workspace-heavy = Ocupa { $size } MB ao ser extraído, mais que a maioria dos visuais
settings-workspace-hint = Um espaço de trabalho é um visual inteiro: layouts, paleta, aparência. Aplicar um substitui os três
settings-workspace-import-failed = Não foi possível importar { $file }
settings-workspace-layout-name-placeholder = Nome do layout
settings-workspace-layouts-empty = Nenhum layout ainda
settings-workspace-layouts-hint = Principal e mini são os dois entre os quais o botão de mini player da barra de menus alterna. Um layout com Tamanho da janela devolve a janela ao tamanho em que foi deixado
settings-workspace-name-placeholder = Nome do espaço de trabalho
settings-workspace-panel-preset-unknown-kind = Painel desconhecido
settings-workspace-panel-presets-empty = Nenhuma predefinição de painel ainda
settings-workspace-panel-presets-hint-after = em qualquer menu de painel. Elas pertencem só a este espaço de trabalho; outro não vai tê-las.
settings-workspace-panel-presets-hint-before = Um painel configurado em cada uma, salva pelo menu do próprio painel e trazida de volta por
settings-workspace-role-mini = Mini
settings-workspace-role-primary = Principal
settings-workspace-role-size = Tamanho da janela
settings-workspace-section-assets = Arquivos
settings-workspace-section-composition = Composição
settings-workspace-section-global-presets = Predefinições globais
settings-workspace-section-icons = Ícones
settings-workspace-section-layouts = Layouts
settings-workspace-section-panel-presets = Predefinições de painel
settings-workspace-section-workspaces = Espaços de trabalho
settings-workspace-tree-empty-slot = Slot vazio
settings-workspace-tree-split = { $axis ->
        [rows] Linhas
       *[columns] Colunas
    }
settings-workspace-tree-split-placed = { $place ->
        [top] Em cima
        [middle] Meio
        [bottom] Embaixo
        [left] Esquerda
        [right] Direita
        [row] Linha { $n }
       *[column] Coluna { $n }
    }: { $axis ->
        [rows] linhas
       *[columns] colunas
    }
settings-workspace-tree-tabs = Abas
settings-workspace-tree-tabs-showing = Abas, mostrando { $name }
settings-workspace-tree-summary-join = { $before }, { $after }
settings-workspace-tree-summary-more = +{ $count }

## Settings: shared
settings-acoustic-analysis-heading = Análise acústica
settings-analyze-nothing-scanned = Nada escaneado para analisar ainda
settings-common-active = Ativo
settings-common-add = Adicionar
settings-common-analyze-missing = Analisar o que falta
settings-common-built-in = Interno
settings-common-cancel = Cancelar
settings-common-clear = Limpar
settings-common-copy = Copiar
settings-common-database = Banco de dados
settings-common-delete = Excluir
settings-common-done = Pronto
settings-common-download = Baixar
settings-common-program-folders = Pastas de programas
    .description = Pastas onde os programas são procurados antes do PATH, separadas como no PATH. Adicione aqui a pasta do Homebrew se programas instalados com ele aparecerem como ausentes
settings-common-remove = Remover
settings-common-rescan = Reescanear
settings-common-reveal = Mostrar
settings-common-show-card = Ver o cartão
settings-common-stop = Parar
settings-common-stopping = Parando...
settings-common-tags = Tags
settings-common-tracks-count = { $count ->
    [0] { $count } faixas
    [one] { $count } faixa
   *[other] { $count } faixas
}
settings-common-use = Usar
settings-confirm-apply-body = Isto substitui seus layouts, sua paleta e sua aparência pelos do espaço de trabalho.
settings-confirm-apply-imported-body = Ele está salvo nos seus espaços de trabalho. Aplicá-lo agora substitui seus layouts, sua paleta e sua aparência pelos do espaço de trabalho.
settings-confirm-clear = Limpar
settings-confirm-clear-embeddings-body = As descrições vão embora e o espaço volta. Tê-las de novo significa rodar a passagem de análise sobre cada faixa da biblioteca outra vez.
settings-confirm-clear-embeddings-title = Limpar o que "{ $model }" descreveu?
settings-confirm-clear-measured-bpm-body = Todo andamento que o rox descobriu volta a não medido; os números das tags dos seus arquivos ficam. Tê-los de novo significa rodar a passagem de andamento sobre cada uma dessas faixas outra vez.
settings-confirm-clear-measured-bpm-title = Limpar os andamentos medidos?
settings-confirm-intake = Redefinir
settings-confirm-intake-body = As datas de chegada da sua biblioteca são substituídas e não podem ser recuperadas. As datas de modificação podem ter mudado desde que uma faixa foi adicionada, então um arquivo avaliado ou etiquetado depois pode receber uma data mais recente.
settings-confirm-intake-title = Redefinir a data de chegada de todas as faixas?
settings-confirm-overwrite-workspace-body = Isto substitui o espaço de trabalho salvo pelo estado atual.
settings-confirm-overwrite-workspace-title = Sobrescrever o espaço de trabalho "{ $name }"?
settings-confirm-remove-subsonic-body = O acesso é esquecido e as faixas dele saem da biblioteca. Tê-las de novo significa conectar e sincronizar outra vez; desativá-lo, por outro lado, as mantém.
settings-confirm-remove-subsonic-title = Remover "{ $name }"?
settings-library-remove-folder-body = A pasta e as faixas dela saem da biblioteca, e os arquivos ficam no disco.
settings-confirm-delete-workspace-body = Isto exclui o espaço de trabalho salvo e deixa o visual atual como está.
settings-confirm-delete-layout-body = Isto exclui o layout salvo e deixa cada janela como está.
settings-confirm-delete-panel-preset-body = Isto exclui a predefinição salva e deixa cada painel como está.
settings-confirm-delete-asset-body = O arquivo sai do espaço de trabalho, e tudo o que o usa fica sem ele.
settings-dictionary-delete-body = Isto exclui o download de { $size } e mantém o que ele já romanizou.
settings-ffmpeg-delete-body = Isto exclui o download de { $size }. Depois disso, será preciso outro FFmpeg para converter arquivos e reproduzir capas em vídeo.
settings-mlmodels-delete-body = Isto exclui o download de { $size } e mantém os vetores que ele já calculou.
settings-sidebar-data-folder = Pasta de dados
settings-sidebar-settings-file = Arquivo de configurações

## Menubar
menu-about = Sobre
menu-analyze-tempo = Analisar o andamento...
menu-application = Aplicativo
menu-apply-layout = Aplicar layout a esta janela
menu-apply-workspace = Aplicar espaço de trabalho
menu-build-acoustic = Criar vetores acústicos...
menu-chat = IRC
menu-close = Fechar
menu-composition = Composição
menu-console = Console
menu-design-mode = Modo de design
menu-discord = Discord
menu-empty-window = Janela vazia
menu-equalizer = Equalizador
menu-exit = Sair
menu-fill-sort-names = Preencher os nomes de ordenação...
menu-help = Ajuda
menu-pick-color = Escolher uma cor
menu-romanize-library = Romanizar a biblioteca...
menu-download-lyrics = Baixar as letras que faltam...
menu-find-duplicates = Localizar duplicatas...
menu-go-to-time = Ir para um tempo...
menu-tag-genres = Marcar gêneros...
menu-health = Saúde da biblioteca
menu-power-search = Busca avançada
menu-quick-play = Busca
menu-command-palette = Paleta de comandos
menu-hide-menubar = Ocultar a barra de menus
menu-show-menubar = Mostrar a barra de menus
menu-import-workspace = Importar espaço de trabalho...
menu-export-workspace = Exportar espaço de trabalho...
menu-browse-workspaces = Explorar espaços de trabalho...
menu-restore-earlier-layout = Restaurar layout anterior
menu-earlier-layout = { $when } ({ $ago })
menu-library = Biblioteca
menu-measure-replaygain = Medir ReplayGain...
menu-new-ellipsis = Novo...
menu-new-window = Nova janela
menu-new-window-from-layout = Nova janela a partir de um layout
menu-new-window-from-panel = Nova janela a partir de um painel
menu-no-layouts = Nenhum layout
menu-no-presets = Nenhuma predefinição
menu-no-workspaces = Nenhum espaço de trabalho
menu-os-decorations = Decorações do sistema
menu-overlay-shader = Shader de overlay
menu-panel-built-in = Interno
menu-panel-new = Novo...
menu-panel-no-layouts = Nenhum layout
menu-panel-no-presets = Nenhuma predefinição
menu-panel-no-workspaces = Nenhum espaço de trabalho
menu-panel-title = Menu
menu-panels = Painéis
menu-panels-presets = Predefinições
menu-pause = Pausar
menu-playback = Reprodução
menu-remain-in-tray = Continuar na bandeja
menu-report-issue = Relatar um problema
menu-rescan-library = Reescanear a biblioteca
menu-save-layout = Salvar layout
menu-save-workspace = Salvar espaço de trabalho
menu-section-analyze = Analisar
menu-section-app = Aplicativo
menu-section-interface = Interface
menu-section-layouts = Layouts
menu-section-maintain = Manutenção
menu-section-listening = Escuta
menu-section-session = Sessão
menu-section-support = Suporte
menu-section-track = Faixa
menu-section-sleep = Temporizador
menu-section-tuning = Ajustes
menu-section-built-in-panels = Painéis integrados
menu-section-add-on-panels = Painéis complementares
menu-section-saved = Salvos
menu-settings = Configurações
menu-signals = Sinais
menu-song-theming = Tema da música
menu-stats = Estatísticas
menu-recap = Linhas do tempo
menu-tasks = Tarefas
menu-update-available = Atualização disponível
menu-welcome = Boas-vindas
menu-window = Janela
menu-workspace = Espaço de trabalho
menu-workspace-builtin-tag = Interno

# The macOS menu bar has no checkmarks, so a toggle row names what picking
# it does to the setting it carries.
native-menu-show = Mostrar { $what }
native-menu-hide = Ocultar { $what }
native-menu-turn-on = Ligar { $what }
native-menu-turn-off = Desligar { $what }
native-menu-about = Sobre o { $what }
native-menu-check-updates = Verificar atualizações...
native-menu-show-all = Mostrar tudo

## Workspaces
workspace-apply-body = Isto substitui o visual inteiro: layouts, paleta, aparência.
workspace-apply-imported-body = Ele está salvo nos seus espaços de trabalho. Aplicá-lo agora substitui o visual inteiro: layouts, paleta, aparência.
workspace-apply-updated-versions = Versão { $from } para { $to }
workspace-apply-updated-version = Agora versão { $to }
workspace-apply-updated-body = A atualização foi salva sobre a sua cópia dos Complementos. Aplicá-la agora substitui todo o visual: layouts, paleta, aparência. Restaurar visual anterior traz de volta o que você tem agora.
workspace-applied-title = "{ $name }" aplicado
workspace-restored-title = "{ $name }" restaurado
workspace-applied-body = O visual substituído fica guardado até a próxima aplicação.
workspace-restore-previous = Restaurar visual anterior
workspace-restore-earlier-failed = Não foi possível restaurar esse layout
workspace-refreshed-title = { $name } atualizado para esta versão
workspace-refreshed-added = Adicionado: { $names }.
workspace-refreshed-replaced = Atualizado: { $names }.
workspace-refreshed-removed = Removido: { $names }.
workspace-refreshed-undo = Desfazer
workspace-refreshed-undo-failed = Não foi possível desfazer a atualização
workspace-refreshed-part-colours = cores
workspace-refreshed-part-appearance = aparência
workspace-refreshed-part-files = arquivos
workspace-refreshed-part-icons = ícones
workspace-refreshed-part-signals = sinais
workspace-refreshed-part-backdrop-shader = shader de fundo
workspace-refreshed-part-backdrop-renderer = renderizador de fundo
workspace-refreshed-part-main-layout = layout principal
workspace-refreshed-part-mini-layout = layout mini
workspace-refreshed-part-screen-shader = shader de tela
settings-workspace-from-addons = Dos Complementos
settings-workspace-update-available = Atualização disponível
settings-workspace-previous = A última aplicação substituiu { $name }. Ele fica guardado até a próxima.
settings-workspace-previous-unnamed = A última aplicação substituiu um visual sem nome. Ele fica guardado até a próxima.
workspace-apply-screen-shader-named = Aplica o shader de overlay { $name } sobre a janela inteira.
workspace-apply-screen-shader-plain = Aplica um shader de overlay sobre a janela inteira.
workspace-apply-icons = { $count ->
    [one] Substitui um ícone embutido
   *[other] Substitui { $count } ícones embutidos
}
workspace-apply-shader-count = { $count ->
    [one] Inclui { $count } shader: { $names }
   *[other] Inclui { $count } shaders: { $names }
}
workspace-apply-shaders-approve-body = Aprovar deixa que eles rodem nesta máquina. Sem eles, fica mais simples. Nos dois casos eles continuam salvos no espaço de trabalho.
workspace-apply-shaders-plain-body = Parte do visual usa shaders. Sem eles, fica mais simples. Nos dois casos eles continuam salvos no espaço de trabalho.
workspace-byline-author = por { $author }
workspace-byline-version = versão { $version }
workspace-context-add-panel = Adicionar painel
workspace-dialog-apply = Aplicar
workspace-dialog-apply-title = Aplicar "{ $name }"?
workspace-dialog-approve-apply = Aprovar e aplicar
workspace-dialog-cancel = Cancelar
workspace-dialog-close = Fechar
workspace-dialog-close-title = Fechar "{ $name }"?
workspace-dialog-convert-title = Converter este layout em canvas?
workspace-dialog-convert-one = Como uma grade
workspace-dialog-convert-one-body = Como uma grade mantém o layout como está, divisórias e tudo, numa grade que você move e redimensiona por inteiro.
workspace-dialog-convert-each = Cada grupo como item
workspace-dialog-convert-each-body = Cada grupo como item faz de cada grupo de abas uma grade própria, onde ele está agora, para mover, redimensionar e empilhar sozinha. As divisórias entre os grupos somem, então redimensionar um não move mais os vizinhos.
workspace-dialog-convert-body = De qualquer jeito, os painéis ficam iguais até você organizá-los. Não dá para desfazer, então salve o layout antes se quiser recuperá-lo.
workspace-convert-already = Esta janela já é um canvas.
workspace-convert-empty = Não há nada para converter: esta janela ainda não tem painéis.
workspace-export-body = Esses detalhes vão no arquivo, então quem abrir vai ver. Um espaço de trabalho salvo também os guarda.
workspace-export-body-once = Esses detalhes vão no arquivo, então quem abrir vai ver.
workspace-export-fork = Exportar como versão derivada
    .description = Começa com detalhes próprios e cita o original. Desative para manter o nome e os detalhes do original.
workspace-export-unnamed = Uma versão derivada precisa de um nome próprio.
workspace-export-name = Nome
workspace-dialog-export = Exportar
workspace-dialog-layout-name-placeholder = Nome do layout
workspace-dialog-not-now = Agora não
workspace-dialog-overwrite = Sobrescrever
workspace-dialog-overwrite-title = Sobrescrever "{ $name }"?
workspace-dialog-delete-title = Excluir "{ $name }"?
workspace-dialog-remove-title = Remover "{ $name }"?
workspace-dialog-save = Salvar
workspace-dialog-save-layout-title = Salvar layout
workspace-dialog-save-workspace-title = Salvar espaço de trabalho
workspace-dialog-with-shaders = Com shaders
workspace-dialog-without-shaders = Sem shaders
workspace-dialog-workspace-name-placeholder = Nome do espaço de trabalho
workspace-drop-add-queue = Adicionar à fila
workspace-drop-play-now = Tocar agora
workspace-hint-or = ou
workspace-hint-then = depois
workspace-import = Importar
workspace-launcher-hint = Adicione seu primeiro painel para começar a montar, ou escolha uma predefinição em Espaço de trabalho > Aplicar espaço de trabalho
workspace-launcher-need-help = Precisa de ajuda?
workspace-launcher-open-welcome = Abrir a janela de boas-vindas
workspace-launcher-title = Uma janela vazia
workspaces-window-title = Explorar espaços de trabalho
workspaces-window-heading = Explorar espaços de trabalho
workspaces-window-lead = Escolha um para aplicá-lo. Espaço de trabalho > Restaurar layout anterior traz de volta o que você tinha.
workspaces-window-count = { $count ->
    [one] { $count } espaço de trabalho
   *[other] { $count } espaços de trabalho
}
workspaces-window-shelf-all = Todos
workspaces-window-shelf-built-in = Internos
workspaces-window-shelf-saved = Salvos
workspaces-window-find-placeholder = Buscar espaços de trabalho
workspaces-window-none = Nenhum espaço de trabalho corresponde
workspaces-window-tag-live = Em uso
workspaces-window-export = Exportar
workspaces-window-delete = Excluir
workspaces-window-delete-ask = Excluir { $name }?
workspaces-window-get-more = Obter mais
workspace-layout-apply-body = Isto substitui o layout atual desta janela.
workspace-layout-overwrite-body = Isto substitui o layout salvo pelo atual.
workspace-layout-preset-restore-failed = A predefinição de layout desta janela não pôde ser restaurada, então ela começa vazia.
workspace-layout-restore-failed = O layout salvo não pôde ser restaurado, então esta janela começa vazia.
workspace-mini-tip-back = Voltar para o layout completo
workspace-mini-tip-shrink = Encolher para o mini player
workspace-overwrite-body = Isto substitui o espaço de trabalho salvo pelo visual atual.
workspace-panel-locked-close-body = Este painel está fixado no lugar. Fechá-lo o tira do layout.
workspace-trash-title = { $count ->
    [one] Mover 1 arquivo para a lixeira?
   *[other] Mover { $count } arquivos para a lixeira?
}
workspace-trash-body = Arquivos na lixeira saem da biblioteca e das suas pastas, e ficam nela até ela ser esvaziada.
workspace-dialog-trash = Mover para a lixeira
workspace-trash-done = { $count ->
    [one] 1 arquivo movido para a lixeira
   *[other] { $count } arquivos movidos para a lixeira
}
workspace-trash-failed = { $failed } de { $count } não puderam ir para a lixeira
workspace-trash-not-files = Só faixas que são um arquivo próprio podem ir para a lixeira
workspace-save-current = Salvar o atual
workspace-screen-shader-hint-before = Desligue quando quiser com
workspace-workspace-restore-failed = O layout do espaço de trabalho não pôde ser restaurado, então esta janela começa vazia.

## Tasks window
tasks-acoustic-all-described = Todas as { $count } faixas escaneadas estão descritas por { $label }
tasks-acoustic-off = Descrever como as faixas soam está desligado nas Configurações, em Biblioteca
tasks-acoustic-partial = { $label } descreve { $embedded } de { $total } faixas escaneadas
tasks-analyzing = Analisando { $progress }
tasks-bake-writing = Escrevendo tags...
tasks-chip-count = { $count } tarefas
tasks-convert-starting = Iniciando o ffmpeg...
tasks-converting = Convertendo { $progress }
tasks-count-of-total = { $done } de { $total }
tasks-embedding = Incorporando { $progress }
tasks-plugin-job = { $action } { $progress }
tasks-estimate-at = { $estimate } com { $workers }
tasks-import-failed = A última importação falhou: { $error }
tasks-import-reading = Lendo a lista de curtidas...
tasks-import-unmatched = { $count } sem correspondência nesta biblioteca
tasks-importing = Importando { $progress }
tasks-job-acoustic = Análise acústica
tasks-job-convert = Converter áudio
tasks-job-loved-import = Faixas curtidas do Last.fm
tasks-job-plays-import = Contagens de reproduções do Last.fm
tasks-job-replaygain = ReplayGain
tasks-job-scan = Varredura da biblioteca
tasks-job-tempo = Análise de andamento
tasks-last-pass-stopped = A última passagem parou: { $reason }
tasks-last-run-finished = { $count ->
    [0] Última execução concluída, { $count } prontas
    [one] Última execução concluída, { $count } pronta
   *[other] Última execução concluída, { $count } prontas
}
tasks-last-run-stopped = Última execução parou depois de { $count }
tasks-library-busy = A biblioteca está ocupada
tasks-library-scanning = A biblioteca está escaneando
tasks-measuring = Medindo { $progress }
tasks-model-downloading = Um modelo ainda está baixando
tasks-no-library-window = Nenhuma janela de biblioteca está aberta, então isto não pode ser iniciado daqui
tasks-nothing-to-measure = Nada escaneado para medir ainda
tasks-nothing-to-analyze = Nada escaneado para analisar ainda
tasks-rg-all-gain = Todas as { $count } faixas têm um ganho para tocar
tasks-rg-partial = { $missing } de { $total } faixas não têm ganho
tasks-scan-folder-count = { $count ->
    [one] { $count } pasta
   *[other] { $count } pastas
}
tasks-scan-last-scanned = { $folders }, escaneadas pela última vez há { $ago }
tasks-scan-never-scanned = { $folders }, nunca escaneadas
tasks-scan-no-folders = Nenhuma pasta adicionada ainda. Adicione uma nas Configurações, em Biblioteca
tasks-start-analyze-missing = Analisar o que falta
tasks-start-measure-missing = Medir o que falta
tasks-start-rescan = Reescanear
tasks-stop = Parar
tasks-stopping = Parando...
tasks-tempo-all = Todas as { $count } faixas têm andamento
tasks-tempo-counted = { $count ->
    [one] A única faixa tem andamento
   *[other] { $count } faixas têm andamento
}
tasks-tempo-off = Descobrir a que velocidade as faixas correm está desligado nas Configurações, em Biblioteca
tasks-tempo-partial = { $missing } de { $total } faixas não têm andamento
tasks-tempo-refused = { $count ->
    [one] O rox não conseguiu contar a batida de 1 faixa
   *[other] O rox não conseguiu contar a batida de { $count } faixas
}
tasks-timing = Medindo o andamento de { $progress }
tasks-filling = Preenchendo { $progress }
tasks-job-sortnames = Nomes de ordenação
tasks-sortnames-all = Todos os { $count } artistas têm nome de ordenação
tasks-sortnames-non-latin = , { $count } deles fora do alfabeto latino, { $estimate }
tasks-sortnames-nothing = Nada escaneado para consultar ainda
tasks-sortnames-partial = { $missing } de { $total } artistas não têm nome de ordenação
tasks-start-fill-missing = Preencher o que falta
tasks-job-romanize = Romanizar
tasks-reading-takes = , lê-los leva { $estimate }
tasks-romanize-all = { $count ->
    [one] O único título, álbum ou artista tem nome de ordenação
   *[other] Todos os { $count } títulos, álbuns e artistas têm nome de ordenação
}
tasks-romanize-nothing = Nada escaneado para ler ainda
tasks-romanize-partial = { $missing } de { $total } títulos, álbuns e artistas não têm nome de ordenação
tasks-romanizing = Lendo { $progress }
tasks-romanize-skipped = { $count } foram pulados por falta do dicionário japonês
tasks-romanize-skipping = { $kanji } deles são kanji e precisam do dicionário japonês em Configurações > Biblioteca
tasks-start-romanize = Romanizar
tasks-tip = Abrir as tarefas da biblioteca
tasks-window-title = rox - Tarefas
tasks-working-out-missing = Descobrindo o que falta

## Stats window
stats-artist-chip = Artista: { $artist }
stats-artist-clear = Voltar para tudo
stats-artists-aside = clique em um para focar a página nele
stats-bars-daily = Barras diárias, clique em uma para abri-la
stats-bars-days = Barras de { $days } dias, clique em uma para abri-las
stats-bars-hourly = Barras por hora, a visão mais próxima
stats-bars-hours = Barras de { $hours } horas, clique em uma para abrir o dia
stats-bars-weekly = Barras semanais, clique em uma para abri-la
stats-bucket-days = de { $from } a { $to }
stats-bucket-hours = { $date }, das { $from } às { $to }
stats-bucket-listens = { $count ->
    [one] { $count } audição ({ $date })
   *[other] { $count } audições ({ $date })
}
stats-bucket-time = { $time } ({ $date })
stats-card-and = e { $rest }
stats-change-against = { $period ->
    [week] em relação à semana anterior
    [month] em relação aos 30 dias anteriores
    [year] em relação ao ano anterior
    [day] em relação ao dia anterior
   *[days] em relação aos { $days } dias anteriores
}
stats-change-none = { $period ->
    [week] nada na semana anterior
    [month] nada nos 30 dias anteriores
    [year] nada no ano anterior
    [day] nada no dia anterior
   *[days] nada nos { $days } dias anteriores
}
stats-chart-end-day = Meia-noite
stats-chart-start-all = Primeira audição
stats-chart-start-month = Há 30 dias
stats-chart-start-week = Há 7 dias
stats-chart-start-year = Há um ano
stats-click-opens = Clique abre as estatísticas
stats-click-section = Clique
stats-count-menu = Contagem
    .description = Sobre qual janela recente o número conta as audições; a lista que aparece ao passar o mouse sempre mostra todas
stats-empty-all = Nenhuma audição ainda
stats-empty-range = Nenhuma audição neste período
stats-empty-repeats = Nenhuma música foi ouvida mais de uma vez neste período
stats-headline-artist = { $artist }, { $range }
stats-library-aside = o que você tem e não ouve
stats-library-held = { $tracks } faixas, { $size } na memória
stats-library-never = nunca tocadas
stats-library-never-play = Tocar em ordem aleatória
stats-library-once = tocadas uma vez
stats-library-once-play = Dar outra chance
stats-library-played = { $count ->
    [one] { $played } de { $tracks } faixa tocada pelo menos uma vez
   *[other] { $played } de { $tracks } faixas tocadas pelo menos uma vez
}
stats-library-quiet = { $count ->
    [one] álbum sem ouvir há um ano
   *[other] álbuns sem ouvir há um ano
}
stats-library-quiet-play = Tocar um
stats-measure-plays = Reproduções
stats-measure-time = Tempo
stats-now = Agora
stats-open = Abrir estatísticas
stats-open-on-click = Abrir estatísticas ao clicar
    .description = Clicar no widget para abrir a janela de estatísticas, o registro completo de audições
stats-play-these-tracks = Reproduzir estas faixas
stats-play-this-track = Reproduzir esta faixa
stats-plays-count = { $count ->
    [one] { $count } reprodução
   *[other] { $count } reproduções
}
stats-range-all = Desde sempre
stats-range-all-short = Tudo
stats-range-day-short = Dia
stats-range-month = Este mês
stats-range-month-short = Mês
stats-range-span = De { $from } a { $to }
stats-range-today = Hoje
stats-range-week = Esta semana
stats-range-week-short = Semana
stats-range-year = Este ano
stats-range-year-short = Ano
stats-rank-new = novo
stats-readout-section = Leitura
stats-section-albums-by = Top álbuns de { $artist }
stats-section-alongside = Ouvidos junto
stats-section-genres-of = Top gêneros de { $artist }
stats-section-last-listens = Últimas audições
stats-section-library = Sua biblioteca
stats-section-listens = Audições
stats-section-listens-over-time = Audições ao longo do tempo
stats-section-recent-listens = Audições recentes
stats-section-time = Tempo ouvido
stats-section-time-over-time = Escuta ao longo do tempo
stats-section-top-albums = Top álbuns
stats-section-top-artists = Top artistas
stats-section-top-genres = Top gêneros
stats-section-top-playlists = Playlists mais ouvidas
stats-section-top-stations = Estações mais ouvidas
stats-section-top-tracks = Top faixas
stats-section-tracks-by = Top faixas de { $artist }
stats-show-change = Mostrar a variação
    .description = Adicionar um selo com a comparação entre este período e o anterior, para cima ou para baixo; Desde sempre não tem nada atrás
stats-show-number = Mostrar o número
    .description = Desenhar a contagem ao lado do ícone; desligado, fica só o ícone e as contagens vêm ao passar o mouse
stats-since = desde { $date }
stats-station-no-songs = Nenhum título de música ouvido neste período
stats-title = Widget de estatísticas
stats-tooltip-listens = Audições
stats-unknown-row = Não está na sua biblioteca; toque pelo painel Histórico
stats-window-title = rox - Estatísticas

## As linhas do tempo: um ano civil de escuta em uma página

recap-all-headline = Desde { $year } você ouviu { $time }
recap-all-rows = Uma linha por ano
recap-all-rows-sub = clique em um ano para abri-lo
recap-all-years = Todos os anos
recap-arrivals = Chegadas
recap-arrivals-sub = álbuns na ordem em que apareceram
recap-breadth = Amplitude
recap-breadth-albums = Álbuns
recap-breadth-artists = Artistas
recap-breadth-before = { $count } em { $year }
recap-breadth-mark = A marca mostra onde { $year } ficou
recap-breadth-songs = Músicas
recap-breadth-sub = quanta música diferente
recap-card-day = Dia mais longo
recap-card-hour = Hora mais movimentada
recap-card-measured = Medido vs. estimado
recap-card-month = Mês mais movimentado
recap-card-new = Ouvido pela primeira vez
recap-card-weekday = Dia da semana mais movimentado
recap-click-play = Clique para tocar
recap-clock = Relógio de escuta
recap-clock-usual = Normalmente { $hour }
recap-colours = Cores dos gêneros
recap-colours-shift = Deslocamento
recap-colours-spectrum = Espectro
recap-colours-tonal = Tonal
recap-copy = Copiar imagem
recap-day-headline = Em { $day } você ouviu { $time }
recap-day-longest = O dia mais longo de { $year }
recap-days = Dia a dia
recap-days-hint = Clique em um dia para abri-lo
recap-days-sub = cada dia na cor de quem ficou com ele
recap-decade = Anos { $year }
recap-decade-unknown = Desconhecido
recap-decades = Música por década
recap-decades-sub = quando o que você ouviu foi lançado
recap-empty = Nada foi ouvido ainda
recap-eras = Fases
recap-eras-sub = de quem foi o ano, e quando
recap-estimated = { $time } contado pela duração de cada faixa
recap-genres = Gêneros ao longo do ano
recap-genres-hint = Clique em um mês para abri-lo
recap-genres-sub = do que os meses foram feitos
recap-habit-concentration = Concentração
recap-habit-concentration-means = Tempo nos seus dez artistas mais ouvidos
recap-habit-consistency = Constância
recap-habit-consistency-means = Dias com alguma escuta
recap-habit-discovery = Descoberta
recap-habit-discovery-means = Tempo em músicas novas para você
recap-habit-replay = Repetição
recap-habit-replay-means = Reproduções que foram repetições
recap-habit-variance = Variação
recap-habit-variance-means = O quanto os dias foram desiguais
recap-habits = Impressão digital
recap-habits-hint = Constância: dias com alguma escuta. Descoberta: tempo em músicas novas para você. Variação: o quanto os dias foram desiguais. Concentração: tempo nos seus dez artistas mais ouvidos. Repetição: reproduções que foram repetições.
recap-headline = Em { $year } você ouviu { $time }
recap-hours = Hora a hora
recap-image-failed = Não foi possível criar a imagem: { $error }
recap-lifelines = Linhas da vida
recap-lifelines-sub = primeira vez, última vez e o pico
recap-measured = { $time } medido durante a reprodução
recap-moment-arrival = { $songs ->
    [one] { $artist } chega: { $songs } música em um dia, nunca ouvida antes
   *[other] { $artist } chega: { $songs } músicas em um dia, nenhuma ouvida antes
}
recap-moment-first = A primeira música do ano foi { $title }, de { $artist }
recap-moment-longest = O dia mais longo: { $time }
recap-moment-return = { $months ->
    [one] { $artist } volta depois de { $months } mês de ausência
   *[other] { $artist } volta depois de { $months } meses de ausência
}
recap-moment-return-years = { $years ->
    [one] { $artist } volta depois de { $years } ano de ausência
   *[other] { $artist } volta depois de { $years } anos de ausência
}
recap-moment-whole = { $times ->
    [one] { $album } tocou do começo ao fim
   *[other] { $album } tocou do começo ao fim { $times } vezes
}
recap-moments = Momentos
recap-moments-sub = com data, e cada um toca de novo
recap-month-busiest = O mês mais movimentado de { $year }
recap-month-headline = Em { $month } você ouviu { $time }
recap-month-of-year = { $month } de { $year }
recap-month-share = { $share } de { $year }
recap-new-artists = { $count ->
    [one] { $count } artista novo
   *[other] { $count } artistas novos
}
recap-new-songs = { $count ->
    [one] { $count } música nova
   *[other] { $count } músicas novas
}
recap-open = Linhas do tempo
recap-replay = Ouvir de novo
recap-replay-day = Ouvir o dia de novo
recap-replay-nothing = Nada daquele momento está na biblioteca para tocar
recap-replay-week = Ouvir a semana de novo
recap-ridges = Uma linha por semana, janeiro ao fundo e dezembro à frente, de segunda a domingo da esquerda para a direita, subindo com as horas ouvidas
recap-ridges-hint = Aponte para uma linha para ver o que você ouviu naquela semana e clique para abri-la
recap-ridges-rows = Uma fileira por semana, janeiro no topo e dezembro embaixo, de segunda a domingo da esquerda para a direita, mais forte quanto mais você ouviu
recap-ridges-rows-hint = Aponte para uma fileira para ver o que você ouviu naquela semana e clique para abri-la
recap-save = Salvar imagem
recap-sittings-hint = Cada bloco é uma sessão, e um clique ouve de novo a partir dali
recap-style = Estilo
recap-style-plate = Placa
recap-style-poster = Pôster
recap-style-print = Impressão
recap-style-vector = Vetor
recap-style-wire = Arame
recap-taste = Como seu gosto mudou
recap-taste-hint = Cada ano é desenhado com a mesma altura, então um ano calmo também mostra do que foi feito
recap-taste-sub = o tempo de cada ano por gênero, como parte daquele ano
recap-thats = Equivale a { $span }
recap-tip-time = { $what }: { $time }
recap-usual-year = Seu ano habitual
recap-weeks = Semana a semana
recap-window-title = rox - Linhas do tempo
recap-week = { $from } a { $to }
recap-week-busiest = A semana com mais música de { $year }
recap-week-click = Clique para abrir esta semana
recap-week-day = { $day }: { $time }
recap-week-day-artist = { $day }: { $time }, principalmente { $artist }
recap-week-days-sub = cada hora mais forte quanto mais você ouviu
recap-week-headline = Naquela semana você ouviu { $time }
recap-week-most = Mais ouvidos da semana
recap-week-nothing = Nada desta semana está na biblioteca para tocar
recap-week-quiet = Nada ouvido
recap-week-song = { $title } de { $artist }
recap-year-label = Ano
stats-export-range = Exportar audições: { $range }
stats-export-artist = Somente { $artist }
stats-export-csv = CSV
stats-export-json = JSON
stats-export-failed = Não foi possível exportar as audições

## Painel de saudação e cartões do widget de estatísticas

greeting-afternoon = Boa tarde
greeting-afternoon-from = Tarde a partir de
    .description = A hora em que começa a saudação da tarde
greeting-evening = Boa noite
greeting-evening-from = Noite a partir de
    .description = A hora em que começa a saudação da noite
greeting-hours-section = Horários
greeting-morning = Bom dia
greeting-morning-from = Manhã a partir de
    .description = A hora, no relógio deste computador, em que começa a saudação da manhã
greeting-night = Ainda por aqui?
greeting-night-from = Madrugada a partir de
    .description = A hora em que começa a saudação da madrugada. Duas saudações na mesma hora deixam a anterior de fora
greeting-show-totals = Mostrar os totais da biblioteca
    .description = Uma linha abaixo da saudação com as faixas, álbuns, artistas e o tempo total da biblioteca
greeting-text-section = Texto
greeting-text-size = Tamanho do texto
greeting-title = Saudação
greeting-totals = { $tracks }, { $albums }, { $artists }, { $time }
stats-card-icons = Ícones dos cartões
    .description = Um ícone ao lado do rótulo de cada cartão
stats-card-none = Nada ainda
stats-card-plays = Reproduções
stats-card-top-album = Álbum mais ouvido
stats-card-top-artist = Artista mais ouvido
stats-cards-section = Cartões
stats-layout = Disposição
    .description = Compacto põe o ícone e o número numa linha; Cartões desenha cada estatística como um cartão, numa fileira que quebra a linha
stats-layout-cards = Cartões
stats-layout-compact = Compacto

## Limpar o histórico de audição: a confirmação que a janela de
## estatísticas e a página de armazenamento levantam.

listens-clear-body = { $imported } de { $total } audições vieram de uma importação do Last.fm: com data onde a conta sabia quando, espalhadas pelos anos onde só sobrou uma contagem. Limpar só essas mantém as audições que o rox viu acontecer; limpar tudo deixa a biblioteca sem registro nenhum.
listens-clear-body-plain = { $listens }, nenhuma vinda de importação: o rox viu todas elas acontecerem. Limpar deixa a biblioteca sem registro nenhum.
listens-clear-button = Limpar histórico
listens-clear-everything = Limpar tudo
listens-clear-imported = Limpar importadas
listens-clear-title = Limpar o histórico de audição?
listens-count = { $count ->
    [one] { $count } audição
   *[other] { $count } audições
}

## Library health window

health-caption-art = { $albums } de { $total }, { $tracks }
health-caption-duplicates = { $groups } em { $tracks }
health-caption-formats = { $unwritable } de { $total }
health-caption-gaps = { $albums } de { $total }
health-caption-missing = { $missing } faltando de { $total }
health-caption-sort = Artistas do álbum { $album_artists }, álbuns { $albums }, títulos { $titles }
health-caption-split = { $tagged } com tag, { $measured } medidos, { $missing } faltando
health-caption-split-refused = { $tagged } com tag, { $measured } medidos, { $missing } faltando, { $refused } sem batida
health-checks-menu = Tags contadas
    .description = Quais das cinco tags principais a leitura conta; a lista ao passar o mouse sempre mostra todas
health-click-opens = O clique abre a saúde da biblioteca
health-click-section = Clique
health-complete = Não falta nada
health-count-groups = { $count ->
    [one] { $count } grupo
   *[other] { $count } grupos
}
health-desc-acoustic = Faixas sem impressão acústica, então não dá para achar nada parecido com elas.
health-desc-art = Álbuns sem capa, nem embutida nos arquivos nem ao lado deles como imagem.
health-desc-duplicates = Grupos de faixas com o mesmo artista, o mesmo título e duração parecida.
health-desc-gaps = Álbuns cuja numeração pula um número, ou em que alguma faixa não tem número nenhum.
health-desc-genre = Faixas cujos arquivos não trazem gênero.
health-desc-rating = Faixas que você ainda não avaliou.
health-desc-replaygain = Faixas sem medição de volume, então tocam mais alto ou mais baixo que o resto.
health-desc-sort-names = Quantos nomes têm nome de ordenação, a grafia que decide o lugar deles na ordem alfabética.
health-desc-tempo = Faixas sem andamento, e é justamente o que a ordenação e a correspondência por BPM leem.
health-desc-writable = Faixas em formatos que o rox lê mas nos quais não consegue gravar tags. Uma variante rara de MP4 fragmentado também recusa a gravação e não entra nesta conta.
health-desc-year = Faixas sem ano de lançamento.
health-drill = Mostrar estes
health-fix-analyze = Analisar o que falta
health-fix-duplicates = Abrir duplicatas
health-fix-genres = Marcar gêneros
health-fix-measure = Medir o que falta
health-fix-fill = Preencher o que falta
health-measuring-art = Analisando capas de álbum, { $done } de { $total }
health-measuring-duplicates = Comparando duplicatas
health-measuring-formats = Lendo formatos de arquivo
health-measuring-gaps = Verificando números de faixa
health-open = Abrir a saúde da biblioteca
health-open-on-click = Abrir a saúde da biblioteca ao clicar
    .description = Clicar no widget para abrir a janela de saúde da biblioteca, onde a cobertura é detalhada
health-overview-complete = { $complete } de { $total } totalmente com tag
health-overview-missing = { $missing } faltando
health-readout-section = Leitura
health-running = Em execução
health-section-audio = Áudio
health-section-files = Arquivos e estrutura
health-section-overview = Visão geral
health-section-tags = Tags
health-show-percent = Mostrar a porcentagem
    .description = Desenhar a cobertura ao lado do ícone; desligado, fica só o ícone e as contagens vêm ao passar o mouse
health-tile-acoustic = Vetores acústicos
health-tile-album = Álbum
health-tile-art = Capa do álbum
health-tile-artist = Artista
health-tile-duplicates = Duplicatas
health-tile-gaps = Lacunas nos álbuns
health-tile-genre = Gênero
health-tile-rating = Avaliação
health-tile-replaygain = ReplayGain
health-tile-sort-names = Nomes de ordenação
health-tile-tempo = Andamento
health-tile-writable = Sem suporte
health-tile-year = Ano
health-tile-title = Título
health-tooltip-missing = Tags faltando
health-waiting = Aguardando
health-widget-title = Widget de saúde
health-window-title = rox - Saúde da biblioteca

## Power search window

power-search-open = Abrir na Busca avançada
power-search-hide-column = Ocultar a coluna
power-search-save = Salvar como
search-seed-caption = { $source }: { $count }
search-window-title = rox - Busca avançada

## About window
about-back = Voltar
about-check-failed = Não foi possível alcançar o GitHub
about-check-for-updates = Verificar atualizações
about-checking = Verificando...
about-download = Baixar
about-downloading = Baixando... { $percent }%
about-get-it = Obter
about-license-lead = O rox é software livre sob a GNU AGPLv3. O código está em
about-major-backup = Uma cópia de cada arquivo que ele altera fica na pasta backup/{ $current } dentro da sua pasta de dados.
about-major-candidate = Esta é uma versão candidata.
about-major-confirm = Baixar e instalar
about-major-converts = A v{ $version } converte suas configurações, espaços de trabalho e biblioteca para um novo formato que o rox v{ $major } não consegue ler.
about-major-elsewhere = A v{ $version } é uma nova versão principal. Ela é instalada a partir da última versão do rox v{ $major }.
about-major-update = Atualizar para a v{ $version }
about-notice-lead = Você deveria ter recebido uma cópia da licença com este programa. Se não, veja
about-release-notes = Notas da versão
about-restart-now = Reiniciar agora
about-third-party = Licenças de terceiros
about-up-to-date = Você está na versão mais recente
about-update-failed = A atualização falhou: { $error }
about-version-available = A versão { $version } está disponível
about-version-ready = A versão { $version } está pronta
about-window-title = rox - Sobre

## FFmpeg setup window

ffmpeg-setup-open = Configurar o FFmpeg...
ffmpeg-setup-title = Configurar o FFmpeg
ffmpeg-setup-about = O rox usa o FFmpeg para converter arquivos e reproduzir capas em vídeo.
ffmpeg-setup-missing = Ele não está instalado neste computador.
ffmpeg-setup-set-path = O FFmpeg definido nas Configurações não roda: { $path }. Baixar um limpa essa configuração.
ffmpeg-setup-label-download = Download
ffmpeg-setup-label-from = Origem
ffmpeg-setup-label-license = Licença
ffmpeg-setup-label-folder = Salvo em
ffmpeg-setup-download = FFmpeg { $version }, { $size } ({ $disk } no disco)
ffmpeg-setup-from-imageio = { $host }, empacotado pelo projeto imageio
ffmpeg-setup-from-riedl = { $host }, compilado por Martin Riedl
ffmpeg-setup-license = GPL versão 3 ou posterior
ffmpeg-setup-choose = Escolher um arquivo...
ffmpeg-setup-testing = Verificando se o arquivo roda
ffmpeg-setup-downloading = Baixando o FFmpeg: { $done } de { $total }
ffmpeg-setup-wrong-file = O arquivo baixado não é o que o rox espera, então foi excluído. Nada foi instalado.
ffmpeg-setup-wont-run = O FFmpeg foi baixado, mas não roda neste sistema, então foi excluído.
ffmpeg-setup-failed = Não foi possível baixar o FFmpeg: { $reason }
ffmpeg-setup-no-build = Não há download do FFmpeg para este sistema. Instale o FFmpeg por conta própria ou escolha o arquivo dele.
ffmpeg-setup-ready = O FFmpeg está pronto.

## Licenses window

licenses-none-match = Nada bate com a busca.
licenses-repository = Repositório
licenses-search = Buscar por nome ou licença
licenses-source = Origem
licenses-unnamed = Nenhuma licença informada
licenses-window-title = rox - Licenças

## Launch failures
launch-window-failed = O rox não conseguiu abrir a janela: { $reason }. Verifique se o rox foi iniciado dentro de uma sessão de desktop.
launch-no-display = O rox não tem uma tela onde abrir a janela: nem WAYLAND_DISPLAY nem DISPLAY estão definidas. Inicie o rox dentro de uma sessão de desktop.
launch-no-wayland = O rox não conseguiu alcançar o compositor Wayland em { $socket }. Verifique se a sessão de desktop está rodando e se WAYLAND_DISPLAY aponta para o socket dela.
launch-no-wayland-x11 = DISPLAY também está definida: remova WAYLAND_DISPLAY para iniciar o rox no X11.
launch-no-x11 = O rox não conseguiu conectar ao display X11 { $display }: { $reason }. Verifique se o servidor X está rodando e se este usuário pode se conectar.
launch-no-gpu = O rox não conseguiu iniciar o driver gráfico: { $reason }. Verifique se há um driver Vulkan instalado para esta GPU.
launch-not-answering = O rox já está rodando com esta pasta de dados, mas não respondeu em 5 segundos. Se a janela dele parou de responder, feche-a ou encerre o processo e inicie o rox de novo.
launch-not-answering-pid = O ID do processo é { $pid }.
launch-consent-title = Converter estes dados para o rox v2?
launch-consent = A v{ $version } foi a última a usar esta pasta de dados.
launch-consent-copies = Primeiro, o rox copia os arquivos da v{ $version } para a pasta backup/{ $version } dentro da pasta de dados.
launch-consent-changes = Depois, converte suas configurações, espaços de trabalho e biblioteca para um novo formato que o rox v1 não consegue ler.
launch-consent-convert = Converter
launch-consent-no-window = O rox precisa de uma janela para perguntar isso. Nada foi alterado.
launch-refused-older-title = Estes dados precisam antes da v{ $version }
launch-refused-older = O rox v2 abre dados salvos pela v{ $version }. Esta pasta de dados foi usada por último por uma versão mais antiga. Atualize para a v{ $version }, abra-a uma vez e inicie o rox v2 de novo. Nenhum dos seus dados foi alterado.
launch-refused-older-files = O rox v2 abre dados salvos pela v{ $version }. Alguns arquivos desta pasta de dados são de uma versão mais antiga. Abra-a uma vez com a v{ $version } e inicie o rox v2 de novo. Nenhum dos seus dados foi alterado.
launch-refused-older-stamped = O rox v2 abre dados salvos pela v{ $version }. Esta pasta de dados foi usada por último pela v{ $found }. Atualize para a v{ $version }, abra-a uma vez e inicie o rox v2 de novo. Nenhum dos seus dados foi alterado.
launch-refused-newer-title = Estes dados são de um rox mais novo
launch-refused-newer = Uma versão mais nova do rox salvou esta pasta de dados. Atualize o rox para abri-la. Nenhum dos seus dados foi alterado.
launch-refused-backup-title = O rox não conseguiu fazer backup dos seus dados
launch-refused-backup = Antes de mudar qualquer coisa, o rox v2 copia os arquivos que a v{ $version } deixou para backup/{ $version } na pasta de dados. Essa cópia falhou: { $reason }. Nenhum dos seus dados foi alterado.
launch-refused-stamp-title = O rox v2 não conseguiu assumir esta pasta de dados
launch-refused-stamp = O rox v2 copiou seus arquivos da v{ $version } para a pasta backup/{ $version }, mas depois não conseguiu gravar a própria marca na pasta de dados. Essa gravação falhou: { $reason }. Nada foi convertido. Verifique se é possível gravar na pasta e inicie o rox v2 de novo.
launch-refused-running-title = Feche o rox antigo primeiro
launch-refused-running = Um rox antigo está rodando com esta pasta de dados. Feche-o e depois inicie o rox v2. Nenhum dos seus dados foi alterado.
launch-refused-folder = Pasta de dados: { $folder }
launch-open-folder = Abrir pasta
launch-refused-get = Baixar a v{ $version }
launch-refused-get-latest = Baixar o rox mais recente
launch-refused-quit = Sair

## Welcome window
welcome-add-folder = Adicionar pasta
welcome-and = e
welcome-back = Voltar
welcome-card-menubar-title = Barra de menus
welcome-card-music-title = Música
welcome-card-panels-title = Painéis
welcome-card-playback-title = Reprodução
welcome-card-rearranging-title = Reorganizar
welcome-card-settings-title = Configurações
welcome-close = Fechar
welcome-design-mode-note = O Modo de design permite adicioná-los e movê-los. Ligue-o com o botão na ponta esquerda da barra de menus.
welcome-done = Pronto
welcome-drop-note = Solte na borda de um painel para dividir ali, no meio para dividir um grupo de abas, ou fora da janela para virar uma janela própria.
welcome-key-left-click = Clique esquerdo
welcome-key-middle-mouse = Botão do meio
welcome-layout-note = Salve um arranjo como layout; um espaço de trabalho junta layouts e paleta num visual que dá para compartilhar.
welcome-menu-add = Adicionar ao menu de aplicativos
welcome-menu-failed = Não foi possível adicionar a entrada no menu
welcome-menu-not-now = Agora não
welcome-menu-note = Um AppImage não se registra sozinho. Isto adiciona uma entrada de lançador e as associações de arquivos de áudio; nada fora da sua pasta pessoal muda.
welcome-menu-title = Adicionar o rox ao menu de aplicativos?
welcome-menubar-after = duas vezes para deixá-la à mostra.
welcome-menubar-before = Com a barra de menus oculta, segure
welcome-menubar-mid = para trazê-la de volta sobre o dock, ou toque
welcome-music-note = O rox escaneia a pasta para a biblioteca e os arquivos ficam onde estão. Mais pastas você adiciona nas configurações, em biblioteca.
welcome-next = Avançar
welcome-or = ou
welcome-panels-note = Toda superfície é um painel.
welcome-pick-color-after = e clique em qualquer coisa para mudar a cor dela.
welcome-pick-color-before = Com ele ligado, segure
welcome-playback-after = avançam e retrocedem.
welcome-playback-before = alterna a reprodução;
welcome-quickplay-after = e ela toca.
welcome-quickplay-before = abre a busca: digite uma faixa, aperte
welcome-rearrange-after = em qualquer ponto de um painel para movê-lo.
welcome-rearrange-before = Arraste uma aba, ou segure
welcome-settings-hint-after = abre as configurações: a paleta, a transparência e o comportamento.
welcome-shelf-caption = Escolher um substitui o visual da janela principal e fecha o tour. Esta janela está sempre em Ajuda > Boas-vindas.
welcome-stage-lead-quick-start = Escolha um espaço de trabalho e a janela principal muda para ele: layouts, paleta, o visual inteiro.
welcome-stage-lead-welcome = O Foobar se ele tivesse sido feito em 20XX.
welcome-stage-title-quick-start = Início rápido
welcome-stage-title-welcome = Bem-vindo ao rox
welcome-step-hint-after = , ou os botões abaixo.
welcome-step-hint-before = Percorra com
welcome-tile-by = por { $author }
welcome-tour-intro = Um tour rápido por onde a música entra e onde o visual é definido. Ele termina na prateleira de espaços de trabalho que vêm junto, um clique cada.
welcome-window-title = rox - Boas-vindas

## Console window
console-clear = Limpar
console-copy = Copiar
console-empty-filtered = Nada nestes níveis
console-empty-none = Nada registrado ainda
console-export = Exportar
console-export-all = Tudo
console-export-minutes = { $minutes ->
    [one] Último minuto
   *[other] Últimos { $minutes } minutos
}
console-filter-error = Erro
console-filter-info = Info
console-filter-warn = Aviso
console-follow = Acompanhar
console-line-count = { $count ->
    [one] { $count } linha
   *[other] { $count } linhas
}
console-open-button = Abrir console
console-reveal = Mostrar
console-window-title = rox - Console

## Signals window
signals-intro = Um sinal transforma a música num número entre 0 e 1 que pode mover coisas na tela. Escolha o que seguir:
signals-no-library = Nenhuma janela de biblioteca está aberta, então estes não mostram áudio. As edições continuam sendo salvas.
signals-use = Para usar um sinal, clique com o botão direito num valor no inspetor do canvas ou adicione uma rota nas configurações de um painel de shader. Mudar um sinal aqui muda tudo que o segue.
signals-window-title = rox - Sinais

## Equaliser
eq-analyzer-bars = Barras
eq-analyzer-off = Sem analisador
eq-analyzer-wave = Onda
eq-band-badge = Selo de bandas
    .description = Mostrar quantas bandas estão fora do plano, num selo sobre o ícone
eq-band-label = Banda { $number }
eq-click-nothing = Nada
eq-click-open = Abrir
eq-click-section = Clique
    .description = O que um clique faz: abre a janela do equalizador, ou liga e desliga a curva inteira onde ela está
eq-click-toggle = Alternar
eq-autoeq = AutoEq
autoeq-window-title = AutoEq
autoeq-placeholder = Buscar fones de ouvido ou intra-auriculares (ex: HD 600, AirPods, Zero)...
autoeq-search = Buscar no AutoEq
autoeq-searching = Buscando no AutoEq...
autoeq-loading = Carregando banco de dados do AutoEq
autoeq-none = Nenhum perfil de fone corresponde a "{ $text }"
autoeq-failed = Erro do AutoEq: { $reason }
autoeq-apply = Aplicar
autoeq-applied = Aplicado
autoeq-import-file = Importar arquivo de predefinição
autoeq-save = Salvar
autoeq-saved = Salvo
autoeq-saved-info = Salvo como "{ $name }"
autoeq-save-failed = Não foi possível gravar o arquivo de predefinição
autoeq-applied-info = Aplicado: { $name } ({ $source })
autoeq-applied-info-preamp = Aplicado: { $name } ({ $source }), pré-amplificação { $db } dB
autoeq-imported-info = Importado: { $name }
autoeq-imported-info-preamp = Importado: { $name }, pré-amplificação { $db } dB
autoeq-read-failed = Não foi possível abrir o arquivo: { $reason }
autoeq-parse-failed = Não foi possível ler o perfil: { $reason }
autoeq-import-untitled = Personalizado
eq-convolver-spatial = Espacial
eq-convolver-profile-label = Perfil
eq-convolver-no-file = Nenhum IR carregado (Crossfeed integrado)
eq-convolver-load = Carregar IR...
eq-convolver-clear = Limpar
eq-convolver-mode-label = Modo
eq-convolver-mode-virtual-stereo = Estéreo virtual
eq-convolver-mode-surround-71 = Surround 7.1
eq-convolver-wet-label = Mixagem processada
eq-convolver-width-label = Largura
eq-convolver-crossfeed-label = Crossfeed
eq-convolver-gain-label = Ganho
eq-convolver-speakers-title = Níveis dos alto-falantes
eq-convolver-reset = Redefinir
eq-convolver-fl = Frontal E
eq-convolver-fr = Frontal D
eq-convolver-fc = Central
eq-convolver-sl = Lateral E
eq-convolver-sr = Lateral D
eq-convolver-bl = Traseiro E
eq-convolver-br = Traseiro D
eq-convolver-layout-hesuvi = HRIR HeSuVi de 14 canais
eq-convolver-layout-true-stereo = True Stereo (4 canais)
eq-convolver-layout-stereo = Estéreo (2 canais)
eq-convolver-layout-mono = Mono (1 canal)
eq-convolver-layout-generic = IR multicanal
eq-convolver-error-load = Não foi possível carregar a resposta ao impulso: { $reason }
eq-flatten = Aplanar
eq-freq-label = Freq
eq-gain-label = Ganho
eq-heading = Equalizador
eq-help-text = Arraste uma banda para movê-la, role o mouse sobre ela para alargar ou estreitar. O processamento roda antes do buffer que alimenta a placa de som, então uma mudança leva cerca de 120 ms para chegar às caixas enquanto esta janela está aberta.
eq-hint-off = Clique para desligar
eq-hint-on = Clique para ligar
eq-hint-open = Clique para abrir o equalizador
eq-open = Abrir equalizador
eq-preset-export = Exportar
eq-preset-export-default = Equalizador
eq-preset-name = Nome da predefinição
eq-preset-save = Salvar predefinição
eq-presets = Predefinições
eq-preset-delete-body = Isto exclui a predefinição e deixa a curva atual como está.
eq-preset-overwrite-body = Isto substitui a predefinição salva pela curva que você ouve agora.
eq-readout-curve = Curva
eq-readout-icon = Ícone
eq-readout-section = Leitura
    .description = O ícone, a curva de resposta como um minigráfico, ou os dois. A curva precisa de uns cinquenta pixels de largura para ser legível
eq-reset-bands = Redefinir bandas
eq-shape-active = { $count ->
    [one] { $count } banda fora do plano, pico { $peak } dB
   *[other] { $count } bandas fora do plano, pico { $peak } dB
}
eq-shape-flat = Plano, todas as bandas em 0 dB
eq-spatial-on = Espacial ligado
eq-status-off = Equalizador desligado
eq-status-on = Equalizador ligado
eq-title = Widget de EQ
eq-widget-section = Widget
eq-width-label = Largura
eq-window-title = rox - Equalizador

## Keymap
keymap-close-window = Fechar janela
    .description = Fechar a janela que estiver na frente. Vale em todo lugar, painéis destacados inclusive
keymap-decrease-font-size = Diminuir o texto
    .description = Baixar um passo o tamanho do texto de todo o aplicativo
keymap-focus-search = Focar a consulta
    .description = Colocar o cursor no campo de busca da biblioteca
keymap-go-to-time = Ir para um tempo
    .description = Digitar um horário e pular para ele
keymap-step-backward = Passo atrás
    .description = Recuar o cursor de reprodução em um passo
keymap-step-forward = Passo à frente
    .description = Avançar o cursor de reprodução em um passo
keymap-group-browsing = Navegação
keymap-group-editing = Edição
keymap-group-library = Biblioteca
keymap-group-playback = Reprodução
keymap-group-view = Visualização
keymap-group-windows = Janelas
keymap-increase-font-size = Aumentar o texto
    .description = Subir um passo o tamanho do texto de todo o aplicativo
keymap-key-backspace = Backspace
keymap-key-delete = Delete
keymap-key-down = Baixo
keymap-key-end = End
keymap-key-esc = Esc
keymap-key-home = Home
keymap-key-insert = Insert
keymap-key-left = Esquerda
keymap-key-page-down = Page Down
keymap-key-page-up = Page Up
keymap-key-right = Direita
keymap-key-space = Espaço
keymap-key-tab = Tab
keymap-key-up = Cima
keymap-mod-alt = Alt
keymap-mod-cmd = Cmd
keymap-mod-ctrl = Ctrl
keymap-mod-fn = Fn
keymap-mod-option = Option
keymap-mod-shift = Shift
keymap-mod-super = Super
keymap-mod-win = Win
keymap-new-window = Nova janela
    .description = Abrir outra janela de trabalho com o layout salvo
keymap-next-track = Próxima faixa
    .description = Pular para a próxima faixa da fila
keymap-open-about = Sobre
    .description = Mostrar a versão e os créditos
keymap-report-issue = Relatar um problema
    .description = Abre o formulário de problemas no rastreador do projeto
keymap-open-chat = IRC
    .description = Abre o canal de IRC do projeto
keymap-open-discord = Discord
    .description = Abre o servidor do Discord do projeto
keymap-open-console = Console
    .description = Abrir o console de log
keymap-open-equalizer = Equalizador
    .description = Abrir a janela do equalizador
keymap-open-preset-picker = Presets do fundo
    .description = Abrir o seletor de presets do Milkdrop para o fundo
keymap-open-quick-play = Busca
    .description = Levantar o campo de buscar e tocar sobre a janela
keymap-open-command-palette = Paleta de comandos
    .description = Encontrar um comando pelo nome e executá-lo
keymap-open-settings = Abrir configurações
    .description = Abrir esta janela
keymap-open-panel-settings = Configurações do painel
    .description = Abre a janela de configurações do painel em foco
keymap-open-health = Saúde da biblioteca
    .description = Abrir a janela de saúde da biblioteca, onde a cobertura de tags e os problemas estruturais são contados
keymap-open-power-search = Busca avançada
    .description = Abre uma janela de busca com a própria consulta, para que buscar aqui não mexa no espaço de trabalho
keymap-open-stats = Abrir estatísticas
    .description = Abrir a janela de estatísticas de audição
keymap-open-recap = Abrir as linhas do tempo
    .description = Abre as linhas do tempo do ano mostrado nas estatísticas, ou do último ano com audições
keymap-export-listens = Exportar audições
    .description = Salva cada audição do período das estatísticas como CSV ou JSON
keymap-open-tasks = Tarefas
    .description = Mostrar no que o rox está trabalhando em segundo plano
keymap-open-welcome = Boas-vindas
    .description = Reabrir a janela de boas-vindas
keymap-play-random = Tocar aleatória
    .description = Sortear uma faixa da biblioteca e tocá-la
keymap-play-similar = Reproduzir similares
    .description = Sorteia uma faixa que soa como a que está tocando. Antes, a biblioteca precisa ser descrita
keymap-previous-track = Faixa anterior
    .description = Voltar para a faixa anterior
keymap-hide-app = Ocultar o rox
    .description = Ocultar todas as janelas do rox, como em qualquer app do Mac. Um clique no ícone do Dock traz todas de volta
keymap-hide-others = Ocultar outros
    .description = Ocultar todos os outros apps, como em qualquer app do Mac. Mostrar tudo, no menu do rox, traz todos de volta
keymap-quit = Sair
    .description = Sair do rox. Vale em todo lugar, já que não existe janela de onde não deveria funcionar
keymap-reset-font-size = Redefinir o texto
    .description = Voltar o tamanho do texto ao padrão
keymap-seek-backward = Retroceder
    .description = Voltar um passo dentro da faixa que toca
keymap-seek-forward = Avançar
    .description = Avançar um passo dentro da faixa que toca
keymap-stamp-line = Marcar linha da letra
    .description = Escrever a posição de reprodução na linha da letra que está sendo editada
keymap-stamp-word = Marcar palavra da letra
    .description = Escrever a posição de reprodução antes da próxima palavra da linha da letra que está sendo editada
keymap-playlist-cut = Recortar playlist ou pasta
    .description = Marcar a playlist ou pasta em que o cursor está no painel Playlists, para colar em uma pasta
keymap-playlist-paste = Colar na pasta
    .description = Mover a playlist ou pasta recortada para a pasta em que o cursor está
keymap-ab-repeat = Repetir A-B
    .description = Marque A, depois B, depois limpe
keymap-ab-clear = Limpar a seção A-B
    .description = Descarta a seção A-B e qualquer passo marcado pela metade
keymap-bookmark = Adicionar marcador
    .description = Criar um marcador na posição atual
keymap-bookmark-named = Adicionar marcador com nome
    .description = Criar um marcador na posição atual e dar um nome
keymap-prev-bookmark = Marcador anterior
    .description = Voltar ao marcador antes da posição atual
keymap-next-bookmark = Próximo marcador
    .description = Avançar ao próximo marcador
keymap-cue = Adicionar ponto
    .description = Colocar um ponto de sessão na posição que toca. Os pontos duram até o rox fechar
keymap-cue-prev = Ponto anterior
    .description = Voltar ao ponto antes do cursor
keymap-cue-next = Próximo ponto
    .description = Avançar ao próximo ponto
keymap-cue-clear = Limpar pontos
    .description = Remover todos os pontos de sessão da faixa em reprodução
keymap-stop-playback = Parar
    .description = Parar a reprodução e liberar a faixa
keymap-toggle-playback = Reproduzir / Pausar
    .description = Iniciar a faixa atual, ou pausá-la onde está
keymap-toggle-post-shader = Alternar o shader de overlay
    .description = Ligar e desligar o shader de tela. Vale em todo lugar, já que um shader pode encobrir os controles que você usaria para desligá-lo
keymap-toggle-zoom = Ampliar o grupo de painéis
    .description = Preencher o dock com o último grupo de painéis clicado, ou sair dele
keymap-type-ahead-next = Próxima correspondência
    .description = Ir para a próxima linha que corresponde ao que foi digitado
keymap-type-ahead-prev = Correspondência anterior
    .description = Voltar para a correspondência anterior do que foi digitado
keymap-next-tab = Próxima aba
    .description = Mostra a próxima aba do grupo de painéis em foco
keymap-prev-tab = Aba anterior
    .description = Mostra a aba anterior do grupo de painéis em foco
keymap-toggle-mute = Mudo
    .description = Silencia a saída sem perder o nível. Pressione de novo para trazê-la de volta
keymap-toggle-shuffle = Alternar embaralhar
    .description = Liga ou desliga o embaralhamento da fila
keymap-cycle-shuffle-mode = Alternar ordem do embaralhamento
    .description = Passa pelas ordens do embaralhamento: aleatória, mais parecidas pelo som ou álbum por álbum
keymap-cycle-loop = Alternar repetição
    .description = Passa a repetição de desligada para todas, para uma e volta ao início
keymap-toggle-stop-after = Parar depois
    .description = Deixa a faixa atual terminar e depois pausa. Pressione de novo para desarmar
keymap-toggle-continuation = Alternar continuar tocando
    .description = Desliga a continuação, ou liga de novo na última estratégia usada
keymap-sleep-off = Cancelar o temporizador de sono
    .description = Cancela um temporizador de sono em andamento, sem mexer na reprodução
keymap-clear-queue = Limpar a fila
    .description = Esvazia a fila do que vem a seguir. A faixa tocando e o contexto em volta ficam
keymap-toggle-favourite = Alternar favorito
    .description = Favorita a faixa que está tocando, ou tira a marca dela
keymap-rename-track = Renomear faixa
    .description = Edita o título da última faixa escolhida em qualquer lista
keymap-trash-selection = Mover a seleção para a lixeira
    .description = Pergunta se os arquivos das faixas escolhidas por último em qualquer lista vão para a lixeira do sistema
keymap-edit-tags = Editar tags
    .description = Abre o editor de tags nas últimas faixas escolhidas em qualquer lista
keymap-play-next = Tocar em seguida
    .description = Põe as últimas faixas escolhidas em qualquer lista logo depois da que está tocando
keymap-add-to-queue = Adicionar à fila
    .description = Põe as últimas faixas escolhidas em qualquer lista atrás das que já estão esperando
keymap-jump-to-playing = Ir para a faixa tocando
    .description = Rola até a faixa que está tocando. O painel em foco pula se puder, senão todos os painéis da janela
keymap-jump-to-playing-in = Ir para a faixa tocando em { $name }
keymap-pick-order = Escolher a ordenação
    .description = Abre a lista de ordenações do painel em foco
keymap-volume-up = Aumentar volume
    .description = Aumenta o volume em um passo
keymap-volume-down = Diminuir volume
    .description = Diminui o volume em um passo
keymap-toggle-crossfade = Alternar crossfade
    .description = Desliga o crossfade, ou liga de novo na última duração usada
keymap-toggle-keep-groupings = Alternar manter agrupamentos juntos
    .description = Liga ou desliga manter juntas, no embaralhar, as faixas com o mesmo agrupamento
keymap-toggle-crossfade-albums = Alternar crossfade dentro dos álbuns
    .description = Alterna se o crossfade pega também as emendas entre faixas contíguas de um álbum
keymap-toggle-speed = Alternar velocidade
    .description = Volta para a velocidade normal, ou para a última que foi definida
keymap-speed-up = Mais rápido
    .description = Toca um passo mais rápido, até o dobro da velocidade
keymap-speed-down = Mais devagar
    .description = Toca um passo mais devagar, até metade da velocidade
keymap-set-speed = Tocar em uma velocidade
    .description = Toca em uma velocidade fixa
keymap-set-speed-to = Tocar em { $speed }
keymap-toggle-keep-pitch = Alternar manter o tom
    .description = Alterna se uma velocidade diferente deixa o tom como estava
keymap-with-argument = { $command }: { $name }
keymap-nightcore = Nightcore
    .description = Tocar a 1,25x sem manter nem alterar o tom, mais rápido e mais agudo
keymap-daycore = Daycore
    .description = Tocar a 0,85x sem manter nem alterar o tom, mais lento e mais grave
keymap-normal-speed = Velocidade normal
    .description = Tocar a 1x sem alterar o tom, deixando Manter o tom como está
keymap-pitch-up = Subir o tom
    .description = Sobe o tom em um semitom, até uma oitava
keymap-pitch-down = Descer o tom
    .description = Desce o tom em um semitom, até uma oitava
keymap-reset-pitch = Redefinir o tom
    .description = Toca no tom que a velocidade dá, sem alteração
keymap-set-pitch = Definir o tom
    .description = Altera o tom em um número fixo de semitons
keymap-set-volume = Definir volume
    .description = Pôr o volume em um quarto, metade, três quartos, no máximo ou em zero
keymap-eq-preset = Predefinição do equalizador
    .description = Carregar uma predefinição salva no equalizador e ligá-lo
keymap-output-device = Dispositivo de saída
    .description = Escolher por onde o som sai
keymap-play-playlist = Tocar uma playlist
    .description = Tocar uma playlist escolhida pelo nome
keymap-play-genre = Tocar um gênero
    .description = Tocar um gênero inteiro, como a busca faz
keymap-restart-track = Reiniciar a faixa
    .description = Tocar a faixa atual desde o começo
keymap-shuffle-by = Embaralhar por
    .description = Ligar o embaralhamento na ordem que você escolher: aleatória, por semelhança ou por álbuns
keymap-sleep-timer = Temporizador de sono
    .description = Parar a reprodução quando o tempo escolhido acabar
keymap-undo-queue = Desfazer mudança na fila
    .description = Desfazer a última mudança feita na fila
keymap-edit-playing-tags = Editar tags da faixa que está tocando
    .description = Abrir o editor de tags na faixa que está tocando
keymap-rate-playing = Avaliar a faixa que está tocando
    .description = Dar estrelas à faixa que está tocando, ou tirá-las
keymap-add-playing-to-playlist = Adicionar a faixa que está tocando a uma playlist
    .description = Pôr a faixa que está tocando no fim de uma playlist
keymap-copy-playing = Copiar artista e título da faixa que está tocando
    .description = Copiar o artista e o título do que está tocando
keymap-reveal-playing = Mostrar a faixa que está tocando na pasta
    .description = Mostrar o arquivo da faixa que está tocando no gerenciador de arquivos
keymap-show-playing-album = Mostrar o álbum da faixa que está tocando
    .description = Abrir a página do álbum que está tocando
keymap-show-playing-artist = Mostrar o artista da faixa que está tocando
    .description = Abrir a página do artista que está tocando
keymap-open-settings-page = Ir para uma página das configurações
    .description = Abrir as configurações na página que você escolher
keymap-open-workspace = Abrir um espaço de trabalho
    .description = Aplicar um espaço de trabalho escolhido pelo nome. Pergunta antes de substituir o atual
keymap-set-theme = Tema
    .description = Mudar para o claro, o escuro ou o que o sistema usa
commands-choose = Escolha uma opção
commands-minutes = { $minutes } min
commands-no-rating = Sem nota
commands-missing-playlist = Playlist ausente
commands-refused = { $command } não pode usar "{ $name }"
commands-nothing-playing = Nada está tocando
commands-not-in-library = A faixa que está tocando não está na biblioteca
commands-not-a-file = A faixa que está tocando não tem arquivo neste computador
commands-nothing-to-undo = Não há mudança na fila para desfazer
commands-similar-not-ready = A ordem por semelhança precisa que a biblioteca seja descrita antes
commands-no-album = A faixa que está tocando não tem álbum
commands-no-artist = A faixa que está tocando não tem artista
commands-ai-off = Essa página só existe com os recursos de IA ligados
commands-gone-playlist = Essa playlist não existe mais
commands-empty-playlist = { $name } não tem faixas
commands-gone-genre = Nenhuma faixa da biblioteca tem o gênero { $name }
commands-gone-preset = Não há predefinição do equalizador chamada { $name }
commands-gone-device = O dispositivo de saída { $name } não está conectado
commands-gone-workspace = Não há espaço de trabalho chamado { $name }
commands-stars = { $count ->
    [one] { $count } estrela
   *[other] { $count } estrelas
}
keymap-cycle-replaygain-mode = Alternar modo do ReplayGain
    .description = Passa pela regra de nivelamento que o motor lê: desligado, faixa, álbum
keymap-toggle-exclusive-output = Alternar saída exclusiva
    .description = Reserva o dispositivo de saída só para o rox, ou devolve. Reconstrói a sessão em andamento
keymap-toggle-eq = Alternar equalizador
    .description = Alterna se o equalizador molda a saída
keymap-flatten-eq = Zerar o equalizador
    .description = Volta todas as bandas do equalizador para 0 dB
keymap-toggle-scrobbling = Alternar scrobbling
    .description = Alterna se as faixas tocadas vão para os serviços de scrobble conectados
keymap-toggle-discord = Alternar presença no Discord
    .description = Alterna se o Discord mostra o que o rox está tocando
keymap-toggle-broadcast = Alternar transmissão Icecast
    .description = Inicia ou para a transmissão para o servidor Icecast definido nas configurações
keymap-toggle-capture = Alternar captura de músicas
    .description = Alterna se as músicas de fontes em streaming são salvas na pasta de capturas
keymap-close-panel = Fechar painel
    .description = Fecha o painel ativo do grupo de painéis em foco
keymap-reopen-closed-panel = Reabrir painel fechado
    .description = Traz de volta ao lugar o último painel que você fechou; campos de texto, canvas, a fila e as playlists mantêm o próprio desfazer nestas teclas
keymap-new-empty-window = Janela vazia
    .description = Abre uma janela de espaço de trabalho sem nada dentro
keymap-open-signals = Sinais
    .description = Abre a janela de sinais, o conjunto por trás das rotas de cada painel
keymap-open-composition = Composição
    .description = Abre a janela de composição: os painéis desta janela como estão organizados, e Converter em canvas
keymap-import-workspace = Importar espaço de trabalho
    .description = Escolhe um arquivo de espaço de trabalho e o adiciona à coleção
keymap-save-layout = Salvar layout
    .description = Dá um nome ao arranjo atual dos painéis e salva como predefinição de layout
keymap-save-workspace = Salvar espaço de trabalho
    .description = Dá um nome ao visual atual e salva como pacote de espaço de trabalho
keymap-toggle-quit-to-tray = Alternar continuar na bandeja
    .description = Alterna se fechar a última janela mantém o rox rodando na bandeja
keymap-toggle-design-mode = Alternar modo de design
    .description = Alterna se os painéis podem ser reorganizados no lugar
keymap-pick-color = Escolher uma cor
    .description = No modo de design, segure para ver quais configurações de cor desenham a parte de um painel sob o ponteiro. Um clique as abre
keymap-convert-layout-to-canvas = Converter layout em canvas
    .description = Transforma o layout desta janela em canvas, depois de uma confirmação
keymap-toggle-theme = Alternar claro / escuro
    .description = Muda para o outro lado da paleta. Vale em todo lugar, já que todas as janelas compartilham o tema
keymap-toggle-resize-lock = Alternar travar o redimensionamento dos painéis
    .description = Alterna se o redimensionamento dos painéis fica reservado ao modo de design
keymap-toggle-menubar = Alternar ocultar a barra de menus
    .description = Mostra a barra de menus da janela, ou a oculta até que Alt seja segurado
keymap-toggle-decorations = Alternar decorações do sistema
    .description = Alterna as janelas do espaço de trabalho entre a moldura do sistema e a própria do rox
keymap-toggle-art-theming = Alternar tema da música
    .description = Alterna se a capa da faixa atual tinge a paleta
keymap-toggle-art-tint = Alternar tema da música nas superfícies e no destaque
    .description = Alterna entre a capa tingir as superfícies e o destaque ou a paleta inteira
keymap-toggle-double-size = Alternar tamanho duplo
    .description = Desenha as janelas principais com o dobro do tamanho pedido pelo espaço de trabalho, ou volta a ele
keymap-toggle-seams = Alternar costuras dos painéis
    .description = Mostra ou oculta as divisórias entre os painéis
keymap-toggle-readings = Alternar leituras dos nomes
    .description = Alterna se os nomes mostram a leitura em vez da grafia das tags
keymap-toggle-watch-folders = Alternar monitoramento de pastas
    .description = Leva as mudanças de arquivos para a biblioteca na hora, ou volta a reescanear à mão
keymap-toggle-backdrop-shader = Alternar shader de fundo
    .description = Liga ou desliga o shader sobre o fundo de capa
keymap-toggle-backdrop-all-windows = Alternar fundo em todas as janelas
    .description = Põe o fundo também atrás das janelas secundárias, ou deixa só nas janelas de espaço de trabalho
keymap-toggle-milkdrop-hard-cuts = Alternar cortes secos do Milkdrop
    .description = Deixa uma batida forte cortar direto para o próximo preset, ou só mesclar entre eles
keymap-random-milkdrop-preset = Preset aleatório do Milkdrop
    .description = Pula o fundo Milkdrop para um preset aleatório da rotação
keymap-toggle-milkdrop-backdrop = Alternar fundo Milkdrop
    .description = Liga ou desliga o visual do Milkdrop atrás da janela
keymap-toggle-milkdrop-lock = Alternar trava do preset do Milkdrop
    .description = Segura o preset atual do Milkdrop, ou deixa ele rodar de novo
keymap-toggle-mini = Alternar layout mini
    .description = Troca entre o layout mini e o principal
keymap-switch-layout = Trocar de layout
    .description = Troca para um layout salvo pelo nome, ou dele volta ao principal
keymap-switch-layout-to = Trocar para { $name }
keymap-view-back = Voltar
    .description = Mostra a visão que a Navegação mostrava antes desta
keymap-view-forward = Avançar
    .description = Mostra de novo a visão que Voltar deixou
keymap-next-view = Próxima visão
    .description = Mostra a próxima visão da faixa, e depois da última volta à primeira
keymap-prev-view = Visão anterior
    .description = Mostra a visão anterior da faixa, e antes da primeira vai à última
keymap-toggle-navigation-fold = Recolher ou expandir a Navegação
    .description = Recolhe o trilho da Navegação em ícones, ou o expande
keymap-show-view = Mostrar visão/aba
    .description = Mostra pelo nome uma visão da Navegação ou um painel em uma aba
keymap-show-view-to = Mostrar { $name }
keymap-run-plugin-action = Executar ação de plugin
    .description = Executa uma ação que um dos seus plugins oferece, na fonte ou na faixa que está tocando
keymap-rescan-library = Reescanear a biblioteca
    .description = Escanear de novo todas as pastas lembradas da biblioteca
keymap-abort-scan = Parar a varredura
    .description = Para uma varredura da biblioteca no próximo arquivo. O que já foi indexado fica
keymap-measure-replaygain = Medir ReplayGain
    .description = Abrir o diálogo que mede o volume das faixas que não o trazem
keymap-analyze-tempo = Analisar o andamento
    .description = Abrir o diálogo que escuta a batida das faixas sem BPM
keymap-build-acoustic = Criar vetores acústicos
    .description = Abrir o diálogo que constrói os vetores que a busca acústica lê
keymap-fill-sort-names = Preencher os nomes de ordenação
    .description = Abrir o diálogo que pede ao MusicBrainz os nomes de ordenação que faltam nos arquivos
keymap-romanize-library = Romanizar a biblioteca
    .description = Abrir o diálogo que lê em letras latinas os títulos, álbuns e artistas que não estão
keymap-download-lyrics = Baixar as letras que faltam
    .description = Abrir o diálogo que busca a letra de cada faixa que não tem
keymap-find-duplicates = Localizar duplicatas
    .description = Abrir o localizador de duplicatas sobre a biblioteca
keymap-tag-genres = Marcar gêneros
    .description = Abrir o marcador de gêneros sobre as faixas sem gênero

## Panel catalog
panel-catalog-album-carousel = Carrossel de álbuns
panel-catalog-artist-grid = Grade de artistas
panel-catalog-biography = Biografia
panel-catalog-cover-art = Capa
panel-catalog-drawer = Gaveta
panel-catalog-eq-widget = Widget de EQ
panel-catalog-filter = Filtro
panel-catalog-folder-tree = Árvore de pastas
panel-catalog-genre-grid = Grade de gêneros
panel-catalog-greeting = Saudação
panel-catalog-health-widget = Widget de saúde
panel-catalog-group-application = Aplicativo
panel-catalog-group-arrangement = Arranjo
panel-catalog-group-catalogue = Catálogo
panel-catalog-group-controls = Controles
panel-catalog-group-details = Detalhes
panel-catalog-group-plugins = Plugins
panel-catalog-group-renderers = Renderizadores
panel-catalog-group-visualizers = Visualizações
panel-catalog-group-widgets = Widgets
panel-catalog-history = Histórico
panel-catalog-bookmarks = Marcadores
panel-catalog-stations = Estações
panel-catalog-menu = Menu
panel-catalog-metadata = Metadados
panel-catalog-navigation = Navegação
panel-catalog-oscilloscope = Osciloscópio
panel-catalog-overlay = Overlay
panel-catalog-playlists = Playlists
panel-catalog-queue = Fila
panel-catalog-queue-widget = Widget de fila
panel-catalog-renderer = Renderizador
panel-catalog-canvas = Canvas
panel-catalog-seek = Posição
panel-catalog-popover = Popover
panel-catalog-slide = Slide
panel-catalog-spectrogram = Espectrograma
panel-catalog-spectrum = Espectro
panel-catalog-stats-widget = Widget de estatísticas
panel-catalog-status = Status
panel-catalog-track-info = Info da faixa
panel-catalog-vu-meter = Medidor VU
panel-catalog-waveform = Forma de onda
panel-catalog-window-controls = Controles de janela

## Updater
updater-already-latest = já está na versão mais recente
updater-checksum-mismatch = o checksum do download é { $digest }, não o { $expected } que a versão informa
updater-checksum-missing-entry = { $sums } não tem entrada para { $name }; recusando um download que não dá para verificar
updater-no-asset = a versão não tem { $name }
updater-no-checksums = a versão não tem { $sums }; recusando um download que não dá para verificar
updater-no-release-build = nenhuma build de lançamento para esta plataforma
updater-overran = o download passou do tamanho que a versão informa
updater-release-changed = a versão mais recente mudou desde a verificação; procure atualizações de novo
updater-short = o download parou em { $done } de { $bytes } bytes
updater-size-mismatch = o servidor ofereceu { $claimed } bytes, a versão informa { $bytes }

## Last.fm
lastfm-import-matching = Comparando com a biblioteca
lastfm-import-read = { $count ->
    [0] { $count } faixas curtidas lidas
    [one] { $count } faixa curtida lida
   *[other] { $count } faixas curtidas lidas
}
lastfm-import-stopped = { $count ->
    [0] Parou depois de { $count } faixas curtidas
    [one] Parou depois de { $count } faixa curtida
   *[other] Parou depois de { $count } faixas curtidas
}
lastfm-import-matched = , { $count } com correspondência
lastfm-import-added = { $count ->
    [0] , { $count } adicionadas aos favoritos
    [one] , { $count } adicionada aos favoritos
   *[other] , { $count } adicionadas aos favoritos
}
lastfm-import-unknown = , { $count } fora da sua biblioteca
lastfm-import-plays-read = { $count ->
    [one] { $count } faixa com reproduções lida
   *[other] { $count } faixas com reproduções lidas
}
lastfm-import-plays-stopped = { $count ->
    [one] Parou depois de { $count } faixa
   *[other] Parou depois de { $count } faixas
}
lastfm-import-plays-matched = , { $count } com correspondência
lastfm-import-plays-updated = { $count ->
    [one] , { $count } reprodução adicionada
   *[other] , { $count } reproduções adicionadas
}
lastfm-import-history = Lendo o histórico de scrobbles
lastfm-import-plays-counts = Lendo as contagens de reprodução
lastfm-import-plays-writing = Escrevendo o histórico de reprodução
lastfm-import-plays-dated = , { $count } com data real
lastfm-import-plays-unknown = , { $count } de músicas fora da sua biblioteca
lastfm-import-plays-stopped-history = Interrompido após { $count } scrobbles

## Tag tools
tags-editor-add-tag = Adicionar
tags-editor-as-column = como coluna
tags-editor-clear-all = limpar tudo
tags-editor-form-view = Formulário
tags-editor-format-unsupported-all = As tags deste formato não podem ser lidas nem escritas.
tags-editor-format-unsupported-some = Alguns destes arquivos estão num formato cujas tags não podem ser lidas nem escritas.
tags-editor-guess-button = Deduzir
tags-editor-guess-folded = { $count ->
    [one] { $status }, mais { $count } não mostrado
   *[other] { $status }, mais { $count } não mostrados
}
tags-editor-guess-help = / casa com a pasta acima, %skip% descarta
tags-editor-guess-match-count = { $hits } de { $total } com correspondência
tags-editor-guess-no-match = nenhuma correspondência
tags-editor-guess-pattern-label = Padrão
tags-editor-loading = Carregando as tags
tags-editor-look-up = Consultar
tags-editor-multiple-values = Vários valores
tags-editor-clear-on-save = Limpar ao salvar
tags-editor-additional-tags = Tags adicionais ({ $count })
tags-editor-remove = remover
tags-editor-replace = substituir
tags-editor-replace-apply = Aplicar
tags-editor-replace-find = Localizar
tags-editor-replace-help = Cada ocorrência é reescrita. Com regex, $1 insere o primeiro grupo. Os resultados são aparados nas bordas.
tags-editor-replace-ignore-case = Ignorar maiúsculas
tags-editor-replace-match-count = { $hits } de { $total } com alteração
tags-editor-replace-regex = Regex
tags-editor-replace-with = Substituir
tags-editor-reveal = Mostrar
tags-editor-save-errors = { $count ->
    [one] { $count } arquivo falhou; { $error }
   *[other] { $count } arquivos falharam; { $error }
}
tags-editor-saving-progress = Salvando { $done }/{ $total }
tags-editor-cue-pinned = Salvo. Linhas PERFORMER adicionadas à folha cue para as faixas manterem o artista que mostravam: { $count }
tags-editor-sort-names = Nomes de ordenação
tags-editor-table-view = Tabela
tags-editor-tag-columns = Tags adicionais
tags-editor-tag-field-conflict = o campo { $field } grava esta tag
tags-editor-tag-key-placeholder = Nome da tag
tags-editor-tag-value-placeholder = Valor
tags-editor-tags-section = Tags
tags-editor-unknown-partial = { $count } de { $total }
tags-editor-unread-count = { $total ->
    [one] Não foi possível ler as tags deste arquivo
   *[other] Não foi possível ler as tags de { $failed } de { $total } arquivos
}
tags-editor-will-clear = vai limpar
tags-editor-will-remove = vai remover
tags-editor-window-title = rox - Editor de tags

# The tag fields as the tag editor and the release matcher name them.
tags-field-file = Arquivo
tags-field-title = Título
tags-field-title-sort = Ordenação de título
tags-field-artist = Artista
tags-field-artist-sort = Ordenação de artista
tags-field-album-artist = Artista do álbum
tags-field-album-artist-sort = Ordenação de artista do álbum
tags-field-album = Álbum
tags-field-album-sort = Ordenação de álbum
tags-field-genre = Gênero
tags-field-year = Ano
tags-field-original-date = Data original
tags-field-track = Nº da faixa
tags-field-disc = Disco
tags-field-comment = Comentário
tags-field-rating = Avaliação
tags-field-composer = Compositor
tags-field-release-type = Tipo de lançamento
tags-field-label = Gravadora
tags-field-media = Mídia
tags-field-release-country = País de lançamento
tags-field-work = Obra
tags-field-grouping = Agrupamento
tags-field-grouping-tip = As faixas de um álbum com o mesmo agrupamento ficam juntas no embaralhar quando “Manter agrupamentos juntos” está ligado.
tags-field-conductor = Regente
tags-field-lyricist = Letrista
tags-field-arranger = Arranjador
tags-field-remixer = Remixador
tags-field-disc-subtitle = Subtítulo do disco
tags-field-movement = Movimento
tags-field-movement-number = Número do movimento
tags-field-catalog-number = Número de catálogo
tags-field-barcode = Código de barras
tags-field-release-status = Status do lançamento
tags-field-asin = ASIN
tags-field-composer-sort = Compositor (ordenação)
tags-field-compilation = Coletânea
tags-field-mb-release-id = Lançamento no MusicBrainz
tags-field-mb-release-group-id = Grupo de lançamentos no MusicBrainz
tags-field-mb-artist-id = Artista no MusicBrainz
tags-field-mb-album-artist-id = Artista do álbum no MusicBrainz
tags-field-mb-disc-id = Disco no MusicBrainz
tags-field-lyrics = Letra
tags-field-tempo = Andamento
tags-field-replay-gain = ReplayGain

tags-guess-empty-segment = o padrão gera um nome de pasta ou arquivo vazio
tags-guess-no-placeholders = sem marcadores
tags-guess-placeholders = Marcadores
tags-guess-skip-renders-nothing = %skip% não tem nada para gerar
tags-guess-unclosed = % sem fechamento
tags-guess-unknown-placeholder = marcador desconhecido %{ $name }%
tags-matcher-blocked-arm = Ative um campo para aplicar
tags-matcher-blocked-no-match = Nenhuma correspondência para aplicar
tags-matcher-blocked-pick = Escolha uma correspondência
tags-matcher-blocked-writing = Escrevendo as tags
tags-matcher-identify = Identificar pelo som
tags-matcher-identify-no-duration = Sem duração da faixa para identificar
tags-matcher-match-count = { $count ->
    [one] 1 correspondência
   *[other] { $count } correspondências
}
tags-matcher-no-matches = Nenhuma correspondência encontrada
tags-matcher-pick-match = Escolha uma correspondência
tags-matcher-search-failed = A busca falhou: { $error }
tags-matcher-searching = Buscando
tags-matcher-tagging = Marcando { $track }
tags-matcher-window-title = rox - Encontrar metadados
tags-rename-blocked-cue = faixa de cue, sem arquivo próprio
tags-rename-blocked-duplicate = duas faixas dão neste nome
tags-rename-blocked-occupied = já existe um arquivo ali
tags-rename-blocked-outside-roots = fora de toda raiz da biblioteca
tags-rename-blocked-unresolved = ainda não está no catálogo
tags-rename-move-error = { $name }: { $error }
tags-rename-move-errors = { $count ->
    [one] { $count } arquivo falhou; { $error }
   *[other] { $count } arquivos falharam; { $error }
}
tags-rename-moving = Movendo { $done }/{ $total }
tags-rename-nothing-to-move = Nada para mover
tags-rename-pattern-help = / cria uma pasta a partir da raiz da biblioteca, sem / renomeia no lugar, a extensão segue o arquivo
tags-rename-pattern-section = Padrão
tags-rename-preview-section = Prévia
tags-rename-unchanged = sem alteração
tags-rename-will-move = Vai mover { $count } de { $total }
tags-rename-window-title = rox - Renomear arquivos
tags-repair-affected-files = Arquivos afetados
tags-repair-section = Reparo
tags-repair-check-to-repair = Marque um arquivo para repará-lo
tags-repair-scanning = Varrendo
tags-repair-scanning-progress = Varrendo { $done }/{ $total }
tags-repair-count = { $count ->
    [one] 1 arquivo
   *[other] { $count } arquivos
}
tags-repair-count-so-far = { $count } até agora
tags-repair-label-scope = Escopo
tags-repair-no-affected = Nenhum arquivo afetado encontrado.
tags-repair-no-folder = Nenhuma pasta para escanear; adicione uma à biblioteca ou escolha uma.
tags-repair-pick-folder = Escolher uma pasta...
tags-repair-progress = Reparando { $done }/{ $total }
tags-repair-repair-button = { $count ->
    [0] Reparar
   *[other] Reparar ({ $count })
}
tags-repair-result = { $count ->
    [one] 1 arquivo reparado
   *[other] { $count } arquivos reparados
}
tags-repair-result-failed = Reparou { $count }, { $failed } com falha
tags-repair-scan-first = Escaneie primeiro
tags-repair-scan-hint = Escaneie para achar arquivos com danos nas tags que uma reescrita conserta.
tags-repair-select-all = Selecionar tudo
tags-repair-select-none = Não selecionar nada
tags-repair-whole-library = Biblioteca inteira
tags-repair-window-title = rox - Reparo de tags

tag-write-failed = O arquivo ficou intacto: { $detail }
tag-write-lyrics-wipe-failed = Não foi possível apagar a letra: { $reason }
tag-write-rating-failed = Não foi possível salvar a avaliação de { $file }: { $reason }
tag-write-refused-format = O rox não consegue gravar tags neste tipo de arquivo. O arquivo não foi alterado.
tag-write-refused-fragmented-mp4 = O rox não consegue gravar tags em um MP4 fragmentado que usa deslocamentos absolutos. O arquivo não foi alterado.
tag-write-refused-mp3-frame = Este MP3 tem um quadro { $frame } compactado, criptografado ou agrupado que o rox não consegue regravar sem mudanças. O arquivo não foi alterado.
tag-write-refused-mp4-atom = Este MP4 tem uma tag { $atom } que o rox não consegue regravar sem mudanças. O arquivo não foi alterado.
tag-write-refused-mp4-entry = Este MP4 tem uma entrada de tag que o rox não consegue ler. O arquivo não foi alterado.
tag-write-refused-old-musepack = Este arquivo Musepack é anterior à versão 7, e o rox não consegue gravar tags nele. O arquivo não foi alterado.
tag-write-refused-opus-comment = Este arquivo Opus tem um comentário que o rox não consegue regravar sem mudanças. O arquivo não foi alterado.
tag-write-refused-opus-cover = Este arquivo Opus tem uma capa que o rox não consegue decodificar. O arquivo não foi alterado.
tag-write-refused-opus-header = O cabeçalho de comentários deste arquivo Opus não pode ser regravado sem mudanças. O arquivo não foi alterado.
tag-write-refused-opus-replaygain = Arquivos Opus usam ganhos R128, então o rox não grava tags ReplayGain neles. O arquivo não foi alterado.
tag-write-refused-opus-stream = As páginas deste arquivo Opus estão dispostas de um jeito que o rox não consegue regravar com segurança. O arquivo não foi alterado.
tag-write-refused-tempo = O rox não consegue gravar um andamento em um arquivo MP4. O arquivo não foi alterado.
tag-write-refused-text-tag = O rox não consegue gravar { $field } neste arquivo. O arquivo não foi alterado.

## Tag write refusals: links, layouts and file access
tag-write-refused-hard-linked = Este arquivo tem mais de um nome no disco (um link físico). Salvar separaria esses nomes em cópias diferentes, então o rox não mexeu nele. O arquivo não foi alterado. Para salvar mesmo assim, ative “Separar links físicos ao salvar” nas configurações da biblioteca.
settings-library-break-hard-links = Separar links físicos ao salvar
    .description = Um arquivo com mais de um nome no disco (um link físico) é recusado quando você salva tags ou uma avaliação nele. Com isto ativado, o salvamento continua: o nome salvo ganha sua própria cópia com as novas tags, e todos os outros nomes ficam com o arquivo antigo como estava
tag-write-refused-mp4-cover-kind = Arquivos MP4 guardam as capas sem dizer qual é qual, então o rox só consegue definir a capa frontal neles. O arquivo não foi alterado.
cover-editor-no-slots = O rox não consegue gravar capas em todos os arquivos selecionados, então não há nada para definir. Capas vão em arquivos MP3, FLAC, Opus, M4A, WavPack, Monkey's Audio e Musepack.
cover-editor-front-only = Arquivos MP4 guardam só uma capa frontal, então os outros tipos ficam ocultos enquanto um deles estiver selecionado.
tag-cue-no-home = Uma folha cue não tem linha para { $field }. Gravá-lo no arquivo de áudio mudaria todas as faixas cortadas dele.
tag-cue-track-number = O número de uma faixa cue é a sua linha TRACK na folha, e o rox não renumera uma folha.
tag-cue-album-wide = Uma folha cue guarda { $field } uma vez só para todas as faixas. Selecione todas as faixas da folha com o mesmo valor para mudá-lo.
tag-cue-quote = { $field } contém aspas duplas, que uma folha cue não consegue guardar.
tag-cue-line-break = { $field } contém uma quebra de linha, que uma folha cue não consegue guardar.
tag-cue-unencodable = { $field } contém { $character }, que o texto { $encoding } desta folha cue não consegue guardar. Salvar a folha como UTF-8 resolve.
tag-cue-guessed-encoding = O rox não tem certeza da codificação desta folha cue, então { $field } aqui só aceita caracteres ASCII simples. Salvar a folha como UTF-8 resolve.
tag-cue-clear-title = Uma faixa cue precisa de um título, então ele não pode ser apagado.
tag-cue-clear-inherited = { $field } desta faixa é o valor da folha cue para todas as faixas, então não pode ser apagado só nesta faixa.
tag-cue-single-track = Esta folha cue tem uma faixa só, então a biblioteca mostra as tags do próprio arquivo de áudio e uma mudança na folha não apareceria.
tag-cue-utf16 = Esta folha cue está salva em UTF-16, que o rox não grava. Salvá-la como UTF-8 resolve.
tag-cue-duplicate-track = Esta folha cue dá o mesmo número a duas faixas, então o rox não sabe quais linhas mudar.
tag-cue-sheet-changed = A folha cue mudou desde a última varredura. Varra a pasta de novo e tente outra vez.
tag-cue-line-encoding = Uma linha que o rox mudaria não é relida na codificação que o rox encontrou para esta folha cue. Salvar a folha como UTF-8 resolve.
tag-cue-encoding-would-change = Depois desta mudança o rox não conseguiria mais saber que esta folha cue está em { $encoding }, e o resto seria lido errado. Salvar a folha como UTF-8 resolve.
tag-cue-cover = A capa de uma faixa cue é guardada no arquivo de áudio, compartilhada por todas as faixas cortadas dele. Selecione todas as faixas desse arquivo no editor de capas para mudá-la.
tag-cue-unchanged = A folha cue não foi alterada.
tag-write-failed-missing = O arquivo não está mais lá, então nada foi gravado.
tag-write-failed-not-a-file = Isto é uma pasta, não um arquivo de música, então nada foi gravado.
tag-write-failed-unreadable = O rox não conseguiu ler as tags deste arquivo, então não gravou nenhuma. O arquivo não foi alterado: { $detail }
tag-write-failed-read-only = O arquivo é somente leitura, então o rox não mexeu nele. Torne-o editável e salve de novo.
tag-write-failed-folder-read-only = O rox não consegue criar arquivos na pasta deste arquivo, e ele salva por meio de uma cópia lá. O arquivo não foi alterado.
tag-write-failed-disk-full = Não há espaço livre suficiente para a cópia pela qual o rox salva. O arquivo não foi alterado.
tag-write-failed-copy = O rox não conseguiu criar a cópia pela qual salva. O arquivo não foi alterado: { $detail }
tag-write-failed-write = O rox não conseguiu gravar as tags na sua cópia. O arquivo não foi alterado: { $detail }
tag-write-failed-verify = A cópia salva não foi lida de volta como deveria, então o rox manteve o original: { $detail }
tag-write-failed-replace = O rox não conseguiu colocar a cópia salva no lugar do arquivo. O arquivo não foi alterado: { $detail }
tag-write-failed-crashed = O leitor de tags parou em algo neste arquivo. O arquivo não foi alterado.


## Convert
convert-arg-names-file = "{ $token }" nomeia um arquivo; o destino vem da pasta e do padrão
convert-section-output = Saída
convert-section-preview = Prévia
convert-arg-not-flag-or-value = "{ $token }" não é uma flag nem um valor para uma
convert-check-wrote-nothing = o ffmpeg saiu limpo mas não escreveu nada
convert-custom-ext-empty = A extensão escolhe o contêiner, então ela é obrigatória
convert-custom-ext-invalid = "{ $ext }" não é um nome de contêiner; letras e dígitos, sem ponto
convert-dialog-browse = Procurar...
convert-dialog-check-passed = o ffmpeg codificou um instante de silêncio com estes, então eles funcionam
convert-dialog-check-waiting = Verificado com o ffmpeg quando você parar de digitar
convert-dialog-checking = Verificando com o ffmpeg
convert-dialog-choose-folder = Escolha uma pasta de destino
convert-dialog-convert-button = Converter
convert-dialog-custom-label = Personalizado
convert-dialog-custom-menu-item = Personalizado...
convert-dialog-custom-note = Os argumentos são separados por espaços, então nada de aspas; a capa incorporada não é copiada em formatos personalizados
convert-dialog-format-not-ready = O formato digitado ainda não passou pelo ffmpeg
convert-dialog-label-extension = Extensão
convert-dialog-label-format = Formato
convert-dialog-label-into = Para
convert-dialog-label-named = Com o nome
convert-dialog-mirror = Espelhar as pastas da biblioteca
convert-dialog-nothing-to-convert = Nada para converter: todas as linhas foram puladas
convert-dialog-pattern-help = / cria uma pasta, o formato define a extensão
convert-dialog-pick-folder = Selecione uma pasta de destino
convert-dialog-span-note = { $count ->
    [one] { $count } recortado de uma imagem de cue e marcado pela biblioteca
   *[other] { $count } recortados de uma imagem de cue e marcados pela biblioteca
}
convert-dialog-will-convert = Vai converter { $count } de { $total }
convert-dialog-window-title = rox - Converter
convert-ffmpeg-silent-failure = o ffmpeg falhou sem dizer por quê
convert-flag-attach = -attach lê um arquivo próprio, o que aqui não é permitido
convert-flag-f = A extensão escolhe o contêiner, então -f não é seu para definir
convert-flag-i = A entrada é a faixa que você escolheu, então -i não é seu para definir
convert-flag-n = -n já está em toda execução
convert-flag-y = Nada aqui sobrescreve, então -y não está disponível; um destino que já existe é pulado
convert-preset-flac = FLAC
convert-preset-mp3-320 = MP3 320 kbps
convert-preset-mp3-v0 = MP3 V0
convert-preset-opus-192 = Opus 192 kbps
convert-preset-wav = WAV
convert-skip-duplicate = duas faixas dão neste nome
convert-skip-exists = já existe
convert-summary-failed = , { $count } com falha
convert-summary-files = { $count ->
    [0] { $count } arquivos
    [one] 1 arquivo
   *[other] { $count } arquivos
}
convert-summary-line = { $files } para { $dest }
convert-summary-skipped = { $count ->
    [0] , { $count } pulados
    [one] , { $count } pulado
   *[other] , { $count } pulados
}
convert-summary-stopped = Parou depois de { $files } para { $dest }
convert-version-answered = { $binary } rodou, mas não informou a versão

## Duplicates
duplicates-auto-select = Selecionar automaticamente
duplicates-check-to-trash = Marque as cópias para mandá-las para a lixeira
duplicates-copy-count = { $count ->
    [one] 2 cópias
   *[other] { $count } cópias
}
duplicates-different-albums = álbuns diferentes
duplicates-filter-placeholder = Filtrar por título, artista ou pasta
duplicates-groups-summary = { $groups ->
    [one] 1 grupo, { $extras ->
        [one] { $extras } cópia extra
       *[other] { $extras } cópias extras
    }
   *[other] { $groups } grupos, { $extras } cópias extras
}
duplicates-library-loading = A biblioteca ainda está carregando; tente de novo daqui a pouco.
duplicates-no-duplicates = Nenhuma duplicata encontrada.
duplicates-no-filter-matches = Nenhum grupo bate com o filtro.
duplicates-policy-newest = Manter a mais nova
duplicates-policy-oldest = Manter a mais antiga
duplicates-policy-quality = Manter a de melhor qualidade
duplicates-scan-hint = Escaneie a biblioteca em busca de faixas que aparecem mais de uma vez.
duplicates-select-none = Não selecionar nada
duplicates-selected-count = { $count ->
    [one] { $count } selecionado
   *[other] { $count } selecionados
}
duplicates-trash-button = { $count ->
    [0] Lixeira
   *[other] Lixeira ({ $count })
}
duplicates-trash-error = { $name }: { $error }
duplicates-trash-result = { $count ->
    [one] 1 arquivo movido para a lixeira
   *[other] { $count } arquivos movidos para a lixeira
}
duplicates-trash-result-failed = Moveu { $count } para a lixeira, { $failed } com falha
duplicates-trashing = Mandando { $done }/{ $total } para a lixeira
duplicates-window-title = rox - Duplicatas

## Marcador de gêneros

tag-genres-empty = Toda faixa tem gênero. Toque algo para marcar de novo.
tag-genres-heading = Marcar gêneros
tag-genres-input-placeholder = Digite um gênero
tag-genres-key-pick = Escolher
tag-genres-key-add = Adicionar à caixa
tag-genres-key-album = Álbum inteiro
tag-genres-library-loading = A biblioteca ainda está carregando; tente de novo daqui a pouco.
tag-genres-no-file = A biblioteca não tem nenhum arquivo para esta faixa.
tag-genres-no-suggestions = Nada a sugerir; digite um gênero.
tag-genres-progress = { $at } de { $total } sem gênero
tag-genres-skip = Pular
tag-genres-thinking = Lendo a vizinhança
tag-genres-undo = Desfazer
tag-genres-unwritable = Esta faixa vive dentro de uma imagem cue compartilhada, então o gênero dela não pode ser escrito. Pule.
tag-genres-window-title = rox - Marcar gêneros
tag-genres-looking-up = Consultando o Last.fm
tag-genres-lookup = Procurar no Last.fm
tag-genres-auto-lookup = Automaticamente
tag-genres-lookup-found = O Last.fm marca { $artist } como: { $tags }
tag-genres-lookup-none = O Last.fm não tem tags para { $artist }.
tag-genres-lookup-off = A busca de artistas online está desligada nas Configurações.
tag-genres-why-acoustic = { $count ->
    [one] { $count } faixa com som parecido
   *[other] { $count } faixas com som parecido
}
tag-genres-why-album = { $count ->
    [one] { $count } faixa neste álbum
   *[other] { $count } faixas neste álbum
}
tag-genres-why-artist = { $count ->
    [one] { $count } faixa deste artista
   *[other] { $count } faixas deste artista
}
tag-genres-why-lookup = Last.fm
tag-genres-album-too = { $count ->
    [one] Marcar o álbum inteiro da faixa e sua { $count } vizinha
   *[other] Marcar o álbum inteiro da faixa e suas { $count } vizinhas
}
tag-genres-apply = Aplicar
tag-genres-queue-ask = Iniciar a fila?
tag-genres-queue-ask-body = Pressionar um número ou clicar em uma sugestão grava esse gênero no arquivo na hora e passa para a próxima faixa. Aplicar um gênero digitado faz o mesmo. Desfazer reverte o último.
tag-genres-write-ask = Mudar o gênero para { $genre }?
tag-genres-write-ask-body = { $count ->
    [one] Isso grava o gênero em { $count } arquivo. Desfazer reverte.
   *[other] Isso grava o gênero em { $count } arquivos. Desfazer reverte.
}
tag-genres-begin = Iniciar fila
tag-genres-col-genre = Gênero
tag-genres-col-match = Afinidade
tag-genres-col-why = Por quê
tag-genres-current-genre = Gênero: { $genre }
tag-genres-idle = Nada está tocando. Inicie a fila para percorrer as faixas sem gênero, ou toque algo para marcar de novo.
tag-genres-idle-selected = Nada selecionado. Selecione uma faixa para marcá-la, ou inicie a fila para percorrer as faixas sem gênero.
tag-genres-follow = Seguir
tag-genres-no-genre = Ainda sem gênero
tag-genres-stop = Parar fila
tag-genres-untagged-count = { $count ->
    [one] { $count } faixa sem gênero
   *[other] { $count } faixas sem gênero
}
tag-genres-write-error = { $name }: { $error }
tag-genres-writing = Gravando { $done } de { $total }

## Smart playlists
smart-playlist-damaged = As regras salvas desta playlist estão danificadas e não podem ser lidas nem editadas.
smart-playlist-edit-title = Editar playlist inteligente
smart-playlist-limit-label = Limite
smart-playlist-limit-placeholder = Sem limite
smart-playlist-locked = As regras desta playlist foram salvas por uma versão mais recente do rox e não podem ser editadas aqui.
smart-playlist-match-count = { $count ->
    [0] { $count } faixas correspondem
    [one] 1 faixa corresponde
   *[other] { $count } faixas correspondem
}
smart-playlist-matched-tracks = Faixas correspondentes
smart-playlist-new-title = Nova playlist inteligente
smart-playlist-no-matches = Nenhuma faixa corresponde
smart-playlist-query-label = Consulta
smart-playlist-sort-default = Ordem padrão
smart-playlist-sort-added = Adicionada
smart-playlist-sort-label = Ordenação
smart-playlist-unknown-field = "{ $field }:" não é um campo, então o termo casa como texto simples
smart-playlist-any-text = Qualquer texto
smart-playlist-face-rules = Regras
smart-playlist-face-text = Texto
smart-playlist-find-by = Encontrar por
smart-playlist-more-tags = Mais tags
smart-playlist-no-rule = As regras não conseguem mostrar "{ $term }", então esta consulta fica como texto
smart-playlist-op-at-least = é pelo menos
smart-playlist-op-at-most = é no máximo
smart-playlist-op-empty = está vazio
smart-playlist-op-has = contém
smart-playlist-op-has-not = não contém
smart-playlist-op-in = está em
smart-playlist-op-is = é
smart-playlist-op-is-not = não é
smart-playlist-op-less = é menos de
smart-playlist-op-more = é mais de
smart-playlist-op-never = nunca
smart-playlist-op-no = não
smart-playlist-op-not-in = não está em
smart-playlist-op-not-within = não nos últimos
smart-playlist-op-older = há mais de
smart-playlist-op-within = nos últimos
smart-playlist-op-yes = sim
smart-playlist-rule-add = Adicionar regra
smart-playlist-rule-blank = Sem valor, a regra é ignorada
smart-playlist-rule-blank-number = Sem número, a regra é ignorada
smart-playlist-rule-every = Uma faixa precisa atender a todas as regras
smart-playlist-rule-never-in = Inclui faixas nunca reproduzidas
smart-playlist-rule-never-out = Deixa de fora faixas nunca reproduzidas
smart-playlist-rule-number = Digite um número inteiro
smart-playlist-rule-length = Digite minutos e segundos, como 3:30
smart-playlist-rule-rate = Digite uma taxa em kHz, como 44.1
smart-playlist-rule-path = Digite o caminho completo, como /Music/Jazz
smart-playlist-rule-quote = A busca não encontra aspas, então elas são removidas
smart-playlist-rule-subfolders = As subpastas também contam
smart-playlist-slip-and = "{ $word }" é buscado como texto. Todos os termos já precisam casar, então tire-o
smart-playlist-slip-days = "{ $term }" não é um número de dias. Escreva como lastplayed:<200d
smart-playlist-slip-folder = Para uma única pasta, escreva o caminho completo depois do sinal de igual, como folder:="/Music/Jazz"
smart-playlist-slip-hyphen = "{ $term }" é buscado como texto. O hífen só exclui em um campo, como -title:live
smart-playlist-slip-lyrics = "{ $term }" é buscado como texto, não dentro das letras. has:lyrics encontra as faixas com letra e -lyrics as que não têm
smart-playlist-slip-not = "{ $word }" é buscado como texto. Para excluir, ponha um hífen em um campo, como -genre:rock
smart-playlist-slip-number = "{ $term }" não é um número. Escreva como { $field }:>=4
smart-playlist-slip-or = Não há OU, então "{ $word }" é buscado como texto. Todos os termos precisam casar
smart-playlist-slip-stars = As notas vão de 0 a 5
smart-playlist-slip-unit = "{ $word }" é buscado como texto. Os dias se escrevem com um d sem espaço, como lastplayed:<200d
smart-playlist-slip-year = Anos não podem ser comparados. year:199 encontra os anos 1990
smart-playlist-unit-days = { $count ->
    [one] dia
   *[other] dias
}
smart-playlist-unit-days-ago = { $count ->
    [one] dia
   *[other] dias
}
smart-playlist-window-title = rox - { $verb }

## Playlist creation
grouping-add-ask = Perguntar
grouping-add-whole = Agrupamento inteiro
grouping-add-onward = Da faixa em diante
grouping-add-picked = Só o que eu escolher
grouping-ask-intro = As faixas de um álbum com a mesma tag Agrupamento podem andar juntas, como músicas que emendam uma na outra. Você escolheu algumas e deixou o resto de fora.
grouping-ask-name = Agrupamento: { $name } ({ $album })
grouping-ask-reach = Esta tag na sua biblioteca: { $reach }
grouping-ask-more-tracks = { $count ->
    [one] Mais { $count } faixa
   *[other] Mais { $count } faixas
}
grouping-ask-more-groupings = { $count ->
    [one] Mais { $count } agrupamento
   *[other] Mais { $count } agrupamentos
}
grouping-ask-others = Outras tags Agrupamento na sua biblioteca: { $count }
grouping-ask-more = Mais { $count }
grouping-ask-queue = O que deve entrar na fila quando você adiciona parte de um agrupamento?
grouping-ask-playlist = O que deve entrar em uma playlist quando você adiciona parte de um agrupamento?
grouping-ask-whole = Adiciona todas as faixas dele, na ordem do álbum.
grouping-ask-onward = Adiciona a faixa que você escolheu e as que vêm depois.
grouping-ask-picked = Adiciona as faixas que você escolheu e mais nada. Escolha isto se as suas tags Agrupamento forem gêneros ou climas.
grouping-ask-adds = Desta vez também: { $titles }
grouping-ask-adds-count = { $count ->
    [one] Desta vez é mais { $count } faixa.
   *[other] Desta vez são mais { $count } faixas.
}
grouping-ask-adds-none = Desta vez não há mais nada a adicionar.
grouping-ask-queue-later = A partir de agora o rox faz isso quando você adiciona à fila e não pergunta de novo. Você pode mudar em Configurações > Reprodução.
grouping-ask-playlist-later = A partir de agora o rox faz isso quando você adiciona a uma playlist e não pergunta de novo. Você pode mudar em Configurações > Reprodução.
grouping-ask-add = Adicionar
playlist-create-not-savable = Dê um nome à playlist para salvá-la
playlist-create-placeholder = Nome da playlist
playlist-create-rename-title = Renomear playlist
playlist-create-title = Nova playlist
playlist-create-folder-title = Nova pasta
playlist-create-folder-rename-title = Renomear pasta
playlist-create-folder-placeholder = Nome da pasta
playlist-create-folder-not-savable = Dê um nome à pasta para salvá-la
playlist-create-in-folder = Em { $folder }
playlist-create-in-rox = No rox
playlist-create-on-service = Em { $service }
playlist-create-where = Onde
playlist-create-window-title = rox - { $verb }
track-title-not-savable = Dê um título à faixa para salvar
track-title-saving = Salvando o título
track-title-window-title = rox - Renomear faixa

## Cover tools
cover-art-back = Verso
cover-art-disc = Disco
cover-art-front = Frente
cover-artwork = Imagem
    .description = Qual imagem mostrar; um slot que o arquivo não tem volta para a capa da frente
cover-animated = Capa animada
    .description = Reproduz uma capa animada da pasta do álbum, como cover.gif, cover.webp ou cover.mp4, enquanto a música toca
cover-animated-needs-ffmpeg = A capa animada deste álbum é um vídeo, e para reproduzi-la é preciso o FFmpeg.
cover-disc-style = Estilo de disco
    .description = Estilizar a imagem como um CD ou como o rótulo de um disco de vinil
cover-disc-off = Desligado
cover-disc-cd = CD
cover-disc-vinyl = Vinil
cover-editor-choose-image = Escolher imagem
cover-editor-from-folder = De { $file } na pasta, não na faixa
cover-editor-multiple = Várias
cover-editor-none = Nenhuma
cover-editor-not-an-image = Esse arquivo não é uma imagem que o rox consiga incorporar
cover-editor-not-decoded = Não foi possível decodificar essa imagem
cover-editor-reading = Lendo a capa atual
cover-editor-remove = Remover
cover-editor-replace = Substituir
cover-editor-revert = Reverter
cover-editor-save-errors = { $count ->
    [one] { $count } arquivo falhou; { $error }
   *[other] { $count } arquivos falharam; { $error }
}
cover-editor-saving-progress = Salvando { $done }/{ $total }
cover-editor-search-online = Buscar online
cover-editor-section = Capa
cover-editor-slot-back = Capa de trás
cover-editor-slot-front = Capa da frente
cover-editor-slot-media = Mídia
cover-editor-slot-artist = Artista
cover-inspector-window-title = rox - Capa
cover-inspector-fit = Ajustar
cover-inspector-actual-size = 1:1
cover-inspector-copy = Copiar
cover-inspector-save = Salvar
cover-inspector-position = { $index } de { $count }
cover-inspector-pixels = { $width } x { $height }
cover-inspector-zoom = { $percent }%
cover-inspect = Ver em tamanho completo
shader-read-error = ao ler { $path }: { $error }
plugin-sync-still-paging = { $collection } ainda está paginando depois de { $pages } páginas
cover-editor-will-remove = Vai remover
cover-editor-window-title = rox - Capa
cover-matcher-blocked-fetching = Buscando a imagem completa
cover-matcher-blocked-no-cover = Nenhuma capa para aplicar
cover-matcher-blocked-pick = Escolha uma capa para aplicá-la
cover-matcher-cover-count = { $count ->
    [one] 1 capa
   *[other] { $count } capas
}
cover-matcher-editor-closed = O editor de capas foi fechado
cover-matcher-no-covers = Nenhuma capa encontrada
cover-matcher-search-failed = A busca falhou: { $error }
cover-matcher-searching = Buscando
cover-matcher-set-cover = Aplicar capa
cover-matcher-setting = Aplicando...
cover-matcher-tile-info = { $provider }  { $width }px
cover-matcher-unsupported-format = Formato de imagem não suportado
cover-matcher-window-title = rox - Encontrar capa
cover-spin = Girar
    .description = Girar o disco enquanto uma faixa toca; vale para o espaço do disco ou para um estilo de disco
cover-spin-disc = Girar o disco
cover-spin-ramp = Aceleração
    .description = Quanto o disco leva para chegar à velocidade cheia, e para desacelerar de volta
cover-spin-speed = Velocidade de giro
    .description = Velocidade cheia, em rotações por minuto
cover-fit = Ajuste
    .description = Encaixar mostra a imagem inteira; Recortar preenche o painel e corta o excesso; Esticar preenche ignorando a proporção
cover-fit-crop = Recortar
cover-fit-letterbox = Encaixar
cover-fit-stretch = Esticar
cover-search-blocked-format = Não é possível buscar uma capa: o rox não consegue salvá-la neste arquivo ({ $format })
cover-search-blocked-missing = Não é possível buscar uma capa: o arquivo desta faixa não foi encontrado
cover-search-blocked-offline = Não é possível buscar uma capa: todas as fontes de capas estão desativadas em Configurações > { $page }
cover-search-blocked-remote = Não é possível buscar uma capa: esta faixa não é um arquivo neste computador
cover-search-blocked-unlisted = Não é possível buscar uma capa: esta faixa não está na sua biblioteca
cover-suggest-confirm = Confirmar
cover-suggest-confirm-hint = Salvar esta capa nos arquivos do álbum
cover-suggest-failed = Não foi possível salvar a capa: { $reason }
cover-title = Capa
cover-preset-turntable = Toca-discos
cover-preset-cd-player = CD Player
cover-preset-disc-scan = Disco escaneado
cover-preset-preview = Prévia

## Lyrics
lyrics-always-centered = Sempre centralizado
    .description = Acolchoar as pontas para que a primeira e a última linha também possam ficar no centro
lyrics-bold = Negrito
lyrics-build-word-by-word = Seguir as palavras cantadas
    .description = Correr um cursor de leitura pela linha ativa. Sincronizadas faz isso nas letras com um tempo para cada palavra, Sempre estima nas demais
lyrics-edge-bottom = Base
lyrics-edge-top = Topo
lyrics-edit-clear = Remover
lyrics-edit-clear-all-times = Todos os tempos
lyrics-edit-clear-word-times = Tempos das palavras
lyrics-edit-detail-by = Folha por
lyrics-edit-detail-language = Cantada em
lyrics-edit-detail-length = Duração
lyrics-edit-details = Detalhes
lyrics-edit-details-fill = Pegar da faixa
lyrics-edit-format-plain = texto simples
lyrics-edit-hint-line = para marcar uma linha, ou
lyrics-edit-hint-to-save = para salvar,
lyrics-edit-hint-word = para marcar uma palavra
lyrics-edit-language-invalid = Um código de idioma é como en, ja ou ja-Latn
lyrics-edit-loading = Carregando a letra
lyrics-edit-lyrics = Editar letra
lyrics-edit-needs-times = Traduções, leituras e vozes aparecem quando as linhas têm tempos
lyrics-edit-offset = Deslocamento
lyrics-edit-offset-unit = s
lyrics-edit-reading = Leitura
lyrics-edit-reading-for = Leitura de
lyrics-edit-reading-kana = Escreva a leitura em hiragana ou katakana
lyrics-edit-reading-kanji-only = Uma leitura fica sobre os kanji sozinhos, então selecione só os kanji
lyrics-edit-reading-pick = Selecione kanji na letra, ou coloque o cursor ao lado deles, para dar uma leitura
lyrics-edit-reading-placeholder = Como se lê, em kana
lyrics-edit-saves-beside = Salva como { $format } em { $file }, o arquivo { $old } continua
lyrics-edit-saves-sidecar = Salva como { $format } em { $file }
lyrics-edit-saves-store = Salva como { $format } na pasta de letras do rox
lyrics-edit-saves-tag = Salva como { $format } na tag de letra da faixa
lyrics-edit-saving = Salvando
lyrics-edit-section = Letra
lyrics-edit-stamp = Marcar
lyrics-edit-stamp-time = Marcar { $time }
lyrics-edit-stamp-word = Marcar palavra
lyrics-edit-translating = Traduzindo
lyrics-edit-translation = Tradução
lyrics-edit-translation-no-line = Coloque o cursor numa linha da letra para traduzi-la
lyrics-edit-translation-placeholder = Digite a tradução e pressione Enter
lyrics-edit-voice = Voz
lyrics-edit-voice-add = Adicionar
lyrics-edit-voice-for = Voz de
lyrics-edit-voice-no-line = Coloque o cursor numa linha da letra, ou selecione várias, para dar uma voz a elas
lyrics-edit-voice-none = Sem voz
lyrics-edit-voice-placeholder = Nova voz
lyrics-edit-warning-count = { $at } de { $count }
lyrics-edit-warning-empty-voice = Esta voz não tem nome, então a linha fica sem nenhuma
lyrics-edit-warning-line = Linha { $line }
lyrics-edit-warning-offset = O deslocamento não é um número, então é ignorado
lyrics-edit-warning-orphan-background = Este vocal de apoio não tem uma linha da letra acima, então não aparece
lyrics-edit-warning-orphan-translation = Esta tradução não tem uma linha da letra acima, então não aparece
lyrics-edit-warning-reading = Uma leitura vai em kana sobre kanji sozinhos, então esta aparece como texto
lyrics-edit-warning-time = Este tempo não pode ser lido, então a linha não aparece
lyrics-edit-warning-translation = O código de idioma desta tradução não pode ser lido, então ela não aparece
lyrics-edit-warning-translation-voice = Uma tradução segue a voz da sua linha, então a voz aqui é ignorada
lyrics-edit-warning-untimed = Esta linha ainda não tem tempo, então não aparece enquanto a música toca
lyrics-edit-warning-word-time = Um tempo de palavra nesta linha não pode ser lido, então aparece como texto
lyrics-edit-window-title = rox - Editar letra
lyrics-fade-lines-in = Revelar as linhas
    .description = Trazer uma linha do escuro conforme ela vira a linha ativa
lyrics-falloff-edge = Lado do esmaecimento
    .description = De que lado da linha ativa o esmaecimento escurece
lyrics-find-online = Encontrar letra online...
lyrics-follow-playback = Seguir a reprodução
    .description = Deslizar a linha ativa até o meio enquanto uma letra sincronizada toca
lyrics-line-accent = Destacar a linha atual
    .description = Mostrar a linha que está sendo cantada na cor de destaque
lyrics-wheel = Roda do mouse
    .description = O que a roda faz enquanto uma letra sincronizada acompanha a música. Percorrer a letra rola a folha sem mexer na música, volta à linha cantada depois de alguns segundos e não faz nada onde só cabe uma linha. Mover a reprodução pula na música linha por linha
lyrics-wheel-browse = Percorrer a letra
lyrics-wheel-seek = Mover a reprodução
lyrics-font = Fonte
    .description = A tipografia da letra; o padrão segue a fonte do aplicativo
lyrics-furigana = Furigana
    .description = Mostrar as leituras da letra em tamanho pequeno sobre os kanji a que pertencem
lyrics-gap-threshold = Limiar de intervalo
    .description = Quanto uma introdução ou um intervalo precisa durar para ganhar uma pausa
lyrics-follow-words-off = Não
lyrics-follow-words-synced = Sincronizadas
lyrics-follow-words-always = Sempre
lyrics-head-build = Montagem
lyrics-head-fill = Preenchimento
lyrics-hide-upcoming = Ocultar as linhas seguintes
    .description = Manter fora de vista cada linha que o cursor de reprodução ainda não alcançou, para a folha ir se revelando
lyrics-one-line = Uma linha por vez
    .description = Mostra só a linha sendo cantada, centralizada no painel, para caber num painel baixo
lyrics-lead-in-rest = Pausa de entrada
    .description = Mostrar uma pausa em branco antes de uma introdução longa, para que a primeira linha apareça suavemente quando chegar
lyrics-line-falloff = Esmaecimento das linhas
    .description = Quanto cada linha escurece por passo de distância da linha ativa
lyrics-line-spacing = Espaçamento das linhas
    .description = A distância entre as linhas sincronizadas, como múltiplo do tamanho do texto
lyrics-look-again = Buscar de novo
lyrics-mark-dots = Pontos
lyrics-mark-note = Nota
lyrics-marked-notice = Marcada sem letra
lyrics-matcher-blocked-no-match = Nenhuma correspondência para aplicar
lyrics-matcher-blocked-pick = Escolha uma correspondência para aplicar
lyrics-matcher-blocked-saving = Salvando a letra
lyrics-matcher-match-count = { $count ->
    [one] 1 correspondência
   *[other] { $count } correspondências
}
lyrics-matcher-no-query = Esta faixa não tem artista e título para comparar
lyrics-matcher-pick-preview = Escolha uma correspondência para ver a prévia
lyrics-matcher-raw = Texto bruto
lyrics-matcher-search-failed = A busca falhou: { $error }
lyrics-matcher-searching = Buscando
lyrics-matcher-no-matches = Nenhuma correspondência encontrada
lyrics-matcher-synced-tag = { $provider }  sincronizada
lyrics-matcher-word-synced-tag = { $provider }  sincronizada palavra por palavra
lyrics-matcher-window-title = rox - Encontrar letra
lyrics-no-lyrics-notice = Sem letra
lyrics-no-lyrics-track = Sem letra para esta faixa
lyrics-pick-match = { $count ->
    [one] Ver { $count } correspondência
   *[other] Escolher entre { $count } correspondências
}
lyrics-read-head-style = Cursor de leitura
    .description = Como a linha ativa mostra o cursor: um preenchimento de karaokê varrendo a linha, ou cada palavra se montando na sua vez
lyrics-rest-in-gaps = Pausa nos intervalos
    .description = Ir para uma pausa em branco num intervalo instrumental longo em vez de segurar a última linha
lyrics-rest-marker = Marca de pausa
    .description = O que uma linha sem palavras mostra numa letra sincronizada, os intervalos e as linhas em branco
lyrics-hide-notices = Ocultar avisos vazios
    .description = Deixa a face em branco sem faixa ou sem letra; o botão de busca e o nome da música seguem seus próprios interruptores
lyrics-hide-empty = Recolher sem letra
    .description = Sem faixa ou sem letra o painel não ocupa espaço, e os painéis ao redor se juntam
lyrics-search-button = Botão de busca online
    .description = Mostrar o botão de busca na face vazia; o menu do botão direito continua encontrando letras
lyrics-search-online = Buscar online
lyrics-show-song-name = Mostrar o nome da música
    .description = Mostrar o nome da faixa na face vazia, acima da linha de sem letra
lyrics-text-size = Tamanho do texto
    .description = O texto da letra; a altura da linha sincronizada acompanha
lyrics-title = Letra
lyrics-title-unsynced = Título na não sincronizada
    .description = Fixar o título da faixa acima de uma letra não sincronizada, para que um painel curto ainda o mostre
lyrics-translation = Tradução
lyrics-translations = Traduções
    .description = Mostrar a tradução da letra numa linha menor sob cada verso; o menu escolhe o idioma quando há mais de um
lyrics-unsure-notice = Nenhuma correspondência era segura o bastante para salvar
lyrics-unsung-dim = Escurecer o não cantado
    .description = O quanto o preenchimento escurece a parte da linha ativa que ainda não foi cantada
lyrics-voice-colours = Colorir as vozes
    .description = Tingir as linhas de cada voz num dueto ou numa música a várias vozes para destacá-las do resto
lyrics-wipe-lyrics = Apagar a letra
lyrics-word-accent = Destacar palavras novas
    .description = Com Montagem, cada palavra aparece na cor de destaque e depois passa para a cor do texto
lyrics-wrap-lines = Quebrar linhas longas
    .description = Deixar uma linha larga demais para o painel seguir em outra fila em vez de ser cortada
lyrics-preset-karaoke = Karaokê
lyrics-preset-teleprompter = Teleprompter
lyrics-preset-quiet = Discreta

## Analysis passes
pass-acoustic-body = { $model } descobre como cada uma soa, para que a biblioteca consiga achar música parecida com o que está tocando. Tudo roda nesta máquina, e o que já foi descrito é pulado. { $lands }
pass-acoustic-lands-database = Os resultados vão para o banco de dados da biblioteca e seus arquivos ficam em paz.
pass-acoustic-lands-tags = Os resultados vão para o banco de dados da biblioteca e, no caso de MP3, FLAC, Opus, WavPack, Monkey's Audio e Musepack, também para as tags de cada arquivo, para que sejam mantidos se o banco for reconstruído. Os outros formatos ficam só com a cópia no banco de dados.
pass-acoustic-title = { $count ->
    [one] Analisar 1 faixa?
   *[other] Analisar { $count } faixas?
}
pass-analyze = Analisar
pass-estimate-at = { $estimate } com { $workers_phrase }.
pass-estimate-button = Estimar
pass-estimating = Estimando...
pass-measure = Medir
pass-no-estimate = Nada rodou nesta máquina ainda, então não há estimativa. Estimar mede algumas faixas e calcula o resto a partir dali.
pass-replaygain-body = Cada arquivo é decodificado e medido para poder tocar na sonoridade em que foi masterizado. Os álbuns são medidos inteiros quando todas as faixas deles estão sem ganho. { $lands }
pass-replaygain-lands-database = Os números vão para o banco de dados da biblioteca e seus arquivos ficam em paz.
pass-replaygain-lands-tags = Os números são escritos de volta nas tags de cada arquivo, onde todo outro player os lê.
pass-replaygain-title = { $count ->
    [one] Medir 1 faixa?
   *[other] Medir { $count } faixas?
}
pass-tempo-body = Duas janelas de meio minuto de cada arquivo são decodificadas e as batidas contadas, e mais janelas são lidas quando essas duas discordam, para que a biblioteca possa mostrar a que velocidade uma faixa corre. Funciona melhor com música gravada no clique e pula o que não consegue medir. Os números vão para o banco de dados da biblioteca e seus arquivos ficam intactos.
pass-tempo-retry-body = Uma passagem anterior já ouviu essas faixas e não achou batida em nenhuma. Tentar de novo decodifica cada uma outra vez, então só vale a pena depois que a contagem de batidas melhorar.
pass-tempo-retry-title = { $count ->
    [one] Ouvir de novo 1 faixa recusada?
   *[other] Ouvir de novo { $count } faixas recusadas?
}
pass-tempo-title = { $count ->
    [one] Descobrir o andamento de 1 faixa?
   *[other] Descobrir o andamento de { $count } faixas?
}
pass-timing = Medindo algumas faixas
pass-timing-failed = Não foi possível medir esta biblioteca: { $error }
pass-fill = Preencher
pass-sortnames-body = Cada artista é consultado no MusicBrainz para a grafia latina sob a qual ele é ordenado, para que 米津玄師 caia no Y. O serviço permite uma requisição por segundo, e é isso que dita o ritmo. As respostas vão para o banco de dados da biblioteca; seus arquivos nunca são tocados.
pass-sortnames-scope-all = Consultar também os nomes que já são ordenados em alfabeto latino
pass-romanize = Romanizar
pass-romanize-body = Todo título, álbum e artista que ainda não tem nome de ordenação é lido em letras latinas, para que レモン seja encontrado digitando "lemon". Coreano e chinês não precisam de mais nada. Os kanji japoneses precisam do dicionário em Configurações > Biblioteca, e o IPADIC erra nomes com frequência suficiente para que o editor de tags esteja ali para corrigir. As respostas vão para o banco de dados da biblioteca; seus arquivos nunca são tocados.
pass-romanize-title = { $count ->
    [one] Ler 1 nome em letras latinas?
   *[other] Ler { $count } nomes em letras latinas?
}
pass-romanize-skips-kanji = { $kanji } de { $total } valores são kanji e serão pulados até o dicionário japonês ser instalado. Pegue-o em Configurações > Biblioteca.
pass-sortnames-title = { $count ->
    [one] Consultar 1 artista?
   *[other] Consultar { $count } artistas?
}
pass-workers = Processos

## Search
quick-play-comfortable-rows = Linhas folgadas
    .description = Dar mais altura a cada resultado
settings-application-show-in = Cliques em álbuns e artistas
    .description = Adaptável adiciona uma tag ao campo de consulta se o espaço de trabalho tiver um e, se não, abre a busca. Busca sempre abre a busca, também pelo campo de consulta
settings-application-show-in-search = Busca
settings-application-show-in-adaptive = Adaptável
quick-play-whole = Álbuns, artistas e gêneros
    .description = O que um clique em um álbum, artista ou gênero nos resultados faz
quick-play-whole-show = Mostrar
quick-play-track = Faixas
    .description = O que um clique em uma faixa nos resultados faz
quick-play-dim = Escurecer o fundo
    .description = Escurecer a janela principal atrás da busca
quick-play-keep-open = Manter aberta
    .description = Deixar a busca sobre a janela principal aberta depois de uma escolha
quick-play-terms = Termos de busca
    .description = Mostrar termos como title: e year: abaixo dos resultados
quick-play-display = Opções de exibição
quick-play-cover = Capa
    .description = Mostrar uma miniatura da capa à esquerda de cada resultado
quick-play-duration = Duração
    .description = Mostrar a duração de cada resultado à direita
quick-play-search-placeholder = Buscar na biblioteca
quick-play-library-empty = A biblioteca está vazia
quick-play-subtitle = Subtítulo
    .description = Mostrar o artista e o álbum abaixo de cada resultado
quick-play-syntax-absent = Linhas sem valor nenhum
    .example = -year
quick-play-syntax-exclude = Tudo menos as correspondências
    .example = -genre:rock
quick-play-syntax-field = Fixa um campo; use aspas em valores com espaços
    .example = artist:"Daft Punk"
quick-play-syntax-custom = Qualquer outra tag dos seus arquivos, pelo nome
    .example = tag:mood:calm
quick-play-syntax-free = Casa com o título, o artista, o artista do álbum, o álbum ou o gênero
    .example = daft punk
quick-play-syntax-numeric = Compara um número; plays:0 e added:<90d funcionam igual
    .example = rating:>=4
quick-play-syntax-length = Com mais de cinco minutos
    .example = length:>5:00
quick-play-syntax-lyrics = Faixas com letra
    .example = has:lyrics
quick-play-syntax-title = Sintaxe de busca
quick-play-syntax-year = São dígitos, então um prefixo pega a década inteira
    .example = year:199
quick-play-hint-folder = uma pasta e o que há nela
quick-play-hint-not-within = { $count ->
    [one] não no último dia
   *[other] não nos últimos { $count } dias
}
quick-play-hint-not-within-or-never = { $count ->
    [one] não no último dia, ou nunca
   *[other] não em { $count } dias, ou nunca
}
quick-play-hint-older = { $count ->
    [one] há mais de um dia
   *[other] há mais de { $count } dias
}
quick-play-hint-played = reproduzida ao menos uma vez
quick-play-hint-played-more = { $count ->
    [one] reproduzida mais de uma vez
   *[other] reproduzida mais de { $count } vezes
}
quick-play-hint-stars = { $count ->
    [one] 1 estrela
   *[other] { $count } estrelas
}
quick-play-hint-stars-up = { $count ->
    [one] 1 estrela ou mais
   *[other] { $count } estrelas ou mais
}
quick-play-hint-unplayed = nunca reproduzida
quick-play-hint-unrated = sem nota
quick-play-hint-within = { $count ->
    [one] no último dia
   *[other] nos últimos { $count } dias
}
quick-play-syntax-folder = Uma pasta e o que há nela, por qualquer parte do caminho
    .example = folder:"Music/Jazz"
quick-play-syntax-folder-whole = Só essa pasta e o que há nela, pelo caminho completo
    .example = folder:="/Music/Jazz"
quick-play-syntax-recent = Reproduzido nos últimos 30 dias
    .example = lastplayed:<30d
quick-play-syntax-stale = Não reproduzido nos últimos 200 dias, ou nunca
    .example = -lastplayed:<200d
quick-play-tag-album = Álbum
quick-play-tag-artist = Artista
quick-play-tag-genre = Gênero

## Drawer panel
drawer-add-tooltip = Adicionar painel gaveta
drawer-slot-drawer = Painel da gaveta: { $panel }
drawer-answers = Responde a
    .description = Quais escolhas abrem a gaveta: só o painel principal dela, ou qualquer painel fora
drawer-dim = Escurecer
    .description = O quanto o painel principal escurece atrás da gaveta aberta
drawer-edge = Borda
    .description = A borda em que a gaveta descansa e de onde ela desliza
drawer-edge-bottom = Base
drawer-edge-top = Topo
drawer-handle = Alça
    .description = Mostrar a alça na borda do painel. Oculta, nada da gaveta aparece até uma escolha, e a alça então fica enquanto a seleção durar, para que uma gaveta que fechou possa ser puxada de novo
drawer-open-on = Abrir com
    .description = Parar sobre a alça sempre abre a gaveta; seleção adiciona uma escolha no painel principal
drawer-pin-open = Fixar aberta
drawer-reveal = Abertura
    .description = O quanto do painel a gaveta aberta cobre
drawer-scope-elsewhere = Em outro lugar
drawer-scope-main = Painel principal
drawer-title = Gaveta
drawer-trigger-hover = Mouse em cima
drawer-trigger-selection = Seleção

## Popover panel

popover-color = Cor
popover-empty = Vazio. Ative o modo de design para adicionar um painel
popover-fit = Ajustar ao conteúdo
    .description = Abre com a altura da lista que contém, seja qual for a altura abaixo. Um painel sem altura própria abre com a altura abaixo
popover-height = Altura
    .description = A altura do painel aberto. Ele encolhe em uma janela com menos espaço
popover-icon = Ícone
    .description = O ícone do botão. Sem ícone nem rótulo, ele mostra o ícone do painel que abre
popover-label = Rótulo
    .description = O texto do botão, ao lado do ícone ou no lugar dele
popover-preset-playback-menu = Menu de reprodução
popover-slot-panel = Painel do popover: { $panel }
popover-title = Popover
popover-width = Largura
    .description = A largura do painel aberto. Ele encolhe em uma janela com menos espaço

## Mini player
mini-tip-back = Voltar para o layout completo
mini-tip-shrink = Encolher para o mini player

## System tray
tray-open = Abrir
tray-pause = Pausar
tray-play = Reproduzir
tray-quit = Sair

## Window controls
window-controls-close = Fechar
window-controls-maximize = Maximizar
window-controls-exit-fullscreen = Sair da tela cheia
window-controls-fullscreen-zoom = Tela cheia, ou Option-clique para ampliar
window-controls-mini-toggle = Alternar mini
window-controls-minimize = Minimizar
window-controls-pieces = Botões
    .description = Arraste ao longo da barra para reordenar; arraste entre as linhas, ou use o x e o mais de um chip, para esconder e mostrar. O alternar mini aparece assim que um layout mini for atribuído
window-controls-pin = Fixar
window-controls-pin-mini-only = Fixar só no mini
    .description = Mostrar o botão de fixar só enquanto a janela está no layout mini. No Wayland, fixar precisa do KWin e de uma instalação fora do Flatpak
window-controls-pin-tip-off = Parar de manter acima das outras janelas
window-controls-pin-tip-on = Manter acima das outras janelas
window-controls-style = Estilo
    .description = Ícones planos, ou o semáforo do macOS
window-controls-style-icons = Ícones
window-controls-title = Controles de janela
window-controls-traffic-lights = Semáforo

## Section names the audio panels share. Each one heads the same kind of
## rows in the spectrum, VU, oscilloscope and spectrogram settings, so
## they're defined once rather than per panel.
viz-section-analysis = Análise
viz-section-color = Cor
viz-section-peaks = Picos
viz-section-playback = Reprodução
viz-section-scale = Escala
viz-section-signal = Sinal

## Spectrum panel
spectrum-attack = Ataque
    .description = Quanto tempo uma banda leva para subir quase todo o caminho até um nível mais alto
spectrum-axis-labels = Rótulos do eixo
    .description = Marcar a faixa ao longo do painel: oitavas (C1, C2, ...) ou frequências (100, 1k, 10k)
spectrum-bar-gap = Espaço entre barras
    .description = Espaço entre as barras, espaços maiores cabem menos barras
spectrum-bar-width = Largura das barras
    .description = Quão grossa cada barra é desenhada, barras mais finas cabem mais bandas
spectrum-block-gap = Espaço entre blocos
    .description = A costura entre as células de uma pilha
spectrum-block-height = Altura dos blocos
    .description = Quão alta cada célula de uma pilha é desenhada
spectrum-cap-gravity = Gravidade das marcas
    .description = Com que força as marcas de pico caem quando a banda se afasta
spectrum-ceiling = Teto
    .description = Nível que enche uma banda até o topo, então tudo que for mais alto fica preso ali
spectrum-fft-size = Tamanho da FFT
    .description = Janela de análise; curta reage rápido, longa resolve mais fino
spectrum-floor = Piso
    .description = Nível na base das bandas, então tudo que for mais baixo não desenha nada
spectrum-frequency-scale = Escala de frequência
    .description = Como as bandas se espalham pela faixa: log dá a cada oitava a mesma largura, mel segue como a altura é ouvida, linear dá a cada hertz a mesma largura
spectrum-gradient-base-color = Cor de base
    .description = A ponta quieta do gradiente personalizado
spectrum-gradient-cover = Capa
spectrum-gradient-curve = Curva
    .description = Quanto o nível precisa subir antes de assumir a cor da ponta. 1 mistura por igual, valores maiores a reservam para os picos
spectrum-gradient-mode = Gradiente
    .description = Colorir as bandas pela intensidade: o gradiente do tema, as cores da capa com o tema da música, ou um par personalizado
spectrum-gradient-theme = Tema
spectrum-gradient-tip-color = Cor da ponta
    .description = A ponta alta do gradiente personalizado
spectrum-high-bound-description = Frequência mais alta que as barras analisam
spectrum-high-fft-size = Tamanho da FFT alta
    .description = Janela de análise para as bandas acima da divisão
spectrum-hold-on-pause = Segurar na pausa
    .description = Congelar as barras enquanto está pausado em vez de deixá-las cair até o silêncio
spectrum-labels-frequency = Frequência
spectrum-labels-pitch = Altura
spectrum-level-lines = Linhas de nível
    .description = Desenhar linhas de um lado a outro do painel em níveis fixos
spectrum-level-marks = Marcas de nível
    .description = Rotular as linhas de nível em dBFS
spectrum-low-bound-description = Frequência mais baixa que as barras analisam
spectrum-orientation = Orientação
    .description = A borda de onde as bandas crescem
spectrum-outline-bars = Contornar as barras
    .description = Desenhar cada barra como um contorno vazado em vez de um gradiente preenchido
spectrum-outline-width = Largura do contorno
    .description = Espessura do traço das barras vazadas
spectrum-peak-caps = Marcas de pico
    .description = Segurar uma marca no pico recente de cada banda
spectrum-release = Liberação
    .description = Quanto tempo uma banda leva para cair quase todo o caminho quando silencia
spectrum-scale-linear = Linear
spectrum-scale-log = Log
spectrum-scale-mel = Mel
spectrum-section-bands = Bandas
spectrum-split-at = Dividir em
    .description = Onde as zonas se encontram, encaixado na barra mais próxima
spectrum-split-zones = Dividir zonas
    .description = Analisar abaixo e acima de uma frequência de corte com tamanhos de janela diferentes
spectrum-style = Estilo
    .description = Barras clássicas, blocos no estilo LED, ou uma linha sólida
spectrum-style-bars = Barras
spectrum-style-blocks = Blocos
spectrum-style-line = Linha
spectrum-symmetry = Simetria
    .description = Dobrar o espectro em torno do centro; para a frente coloca os graves nas pontas, ao contrário os junta no meio
spectrum-symmetry-forward = Para a frente
spectrum-symmetry-reverse = Ao contrário
spectrum-preset-retro = Retrô
spectrum-preset-smooth = Suave
spectrum-preset-ambient = Ambiente
spectrum-preset-analyzer = Analisador

## Waveform panel
waveform-bar-gap = Espaço entre barras
    .description = Espaço entre as barras, zero as funde numa forma sólida
waveform-bar-width = Largura das barras
    .description = Quão grossa cada barra é desenhada
waveform-outline = Contorno
    .description = Traçar as barras em vez de preenchê-las; barras fundidas se leem como uma forma só
waveform-loudness = Faixa de volume
    .description = Desenhar o nível RMS como uma faixa mais plana dentro da envoltória de picos
waveform-shade-played = Sombrear o que tocou
    .description = Tingir o fundo atrás da parte da faixa que já tocou
waveform-split-bars = Separar cores das barras
    .description = Escolher você mesmo a cor das barras de cada lado do cursor, no lugar da fonte de cor
waveform-played-bars = Barras tocadas
    .description = As barras atrás do cursor
waveform-unplayed-bars = Barras por tocar
    .description = As barras que ainda estão à frente do cursor
waveform-gradient-mode = Origem da cor
    .description = De onde a envoltória e a faixa tiram suas cores: o destaque, o gradiente do tema, a capa, ou um par personalizado
waveform-scrobble-marker = Marca de scrobble
    .description = Uma linha fina onde a faixa conta como scrobble no Last.fm
waveform-bookmarks = Marcadores
    .description = Os marcadores da faixa atual como setas na borda inferior: clique para pular, clique direito para editar
waveform-split-channels = Separar os canais
    .description = Uma linha por canal, esquerdo acima do direito; faixas mono continuam numa linha só
waveform-live-mode = Forma ao vivo
    .description = O que a faixa desenha enquanto uma estação de rádio toca: nada, o som da própria estação, ou uma forma que ela mesma desenha
waveform-live-trace = Traço
waveform-live-motion = Movimento
waveform-live-window = Janela ao vivo
    .description = Segundos de uma estação de rádio que o traço rolante abrange; uma janela maior rola em velocidade menor
waveform-live-expression = Expressão de movimento
    .description = x vai de 0 a 1 ao longo da faixa, t são os segundos do relógio do painel; sin cos tan abs sqrt exp ln floor min max clamp mix, com + - * / ^ pi e parênteses
waveform-live-expression-error = { $reason }, então a faixa desenha a forma padrão

# Why a motion expression didn't parse; $at is the character position.
expr-error-stray = caractere inesperado na posição { $at }
expr-error-unknown = nome desconhecido na posição { $at }
expr-error-arity = número errado de argumentos na posição { $at }
expr-error-unclosed = parêntese sem fechar na posição { $at }
expr-error-ended = a expressão termina cedo demais na posição { $at }
expr-error-trailing = texto sobrando na posição { $at }
expr-error-too-deep = aninhado fundo demais na posição { $at }
expr-error-too-long = longo demais na posição { $at }

waveform-section-live = Ao vivo
waveform-streaming = STREAMING
waveform-unavailable = Forma de onda indisponível para esta faixa
waveform-preset-progress = Progresso
waveform-preset-solid = Sólido
waveform-preset-outline = Contorno
waveform-preset-stereo = Estéreo
waveform-preset-blocks = Blocos

## VU panel
vu-ballistics = Balística
    .description = VU integra a sonoridade devagar; Pico salta para cima e desce suave
vu-ballistics-peak = Pico
vu-ballistics-vu = VU
vu-cap-gravity = Gravidade das marcas
    .description = Com que força as marcas de pico caem quando o medidor se afasta
vu-channels = Canais
    .description = Separar o par estéreo, ou juntar num medidor só
vu-channels-mono = Mono
vu-channels-stereo = Estéreo
vu-db-scale = Escala em dB
    .description = Desenhar linhas de grade rotuladas nas marcas de dB atrás dos medidores
vu-gradient-mode = Gradiente
    .description = Colorir os medidores pelo nível: o gradiente do tema, as cores da capa com o tema da música, ou um par personalizado
vu-hold-on-pause = Segurar na pausa
    .description = Congelar os medidores enquanto está pausado em vez de deixá-los cair até o silêncio
vu-orientation = Orientação
    .description = A borda de onde os medidores crescem
vu-peak-caps = Marcas de pico
    .description = Segurar uma marca no pico recente de cada medidor
vu-section-meter = Medidor
vu-segment-gap = Espaço entre segmentos
    .description = A costura entre as células de uma pilha
vu-segment-height = Altura dos segmentos
    .description = Quão alta cada célula de uma pilha é desenhada
vu-style = Estilo
    .description = Uma coluna sólida, ou segmentos no estilo LED
vu-style-continuous = Contínuo
vu-style-segments = Segmentos
vu-preset-analog = Analógico
vu-preset-led-ladder = Escada de LED
vu-preset-peak-hold = Retenção de pico
vu-preset-mono-strip = Barra mono

## Spectrogram panel
spectrogram-ceiling = Teto
    .description = Nível que corresponde à ponta clara do mapa de cores, então tudo que for mais alto fica preso ali
spectrogram-colormap = Mapa de cores
    .description = Como o volume se converte em cor
spectrogram-colormap-cover = Capa
spectrogram-colormap-grayscale = Tons de cinza
spectrogram-colormap-ice = Gelo
spectrogram-colormap-magma = Magma
spectrogram-colormap-theme = Tema
spectrogram-colormap-viridis = Viridis
spectrogram-direction = Direção
    .description = A borda por onde as novas colunas entram, o que também decide se o eixo de frequência sobe pelo painel ou o atravessa
spectrogram-fft-size = Tamanho da FFT
    .description = Tamanho da janela de análise, um equilíbrio entre a rapidez com que uma coluna acompanha um transiente e o quanto ela separa duas notas graves
spectrogram-floor = Piso
    .description = Nível que corresponde à ponta escura do mapa de cores, então tudo que for mais baixo se lê como fundo
spectrogram-grid = Grade
    .description = Linhas de frequência sobre a imagem
spectrogram-high-bound = Limite superior
    .description = Topo do eixo de frequência, limitado abaixo de Nyquist para descartar as oitavas mais altas, quase silenciosas
spectrogram-history = Histórico
    .description = Quantas colunas o painel guarda antes que a mais antiga role para fora
spectrogram-hold-on-pause = Segurar na pausa
    .description = Manter a imagem parada na pausa em vez de deixar silêncio rolar para dentro dela
spectrogram-labels = Rótulos
    .description = Os números de frequência ao longo da régua, onde o painel tem espaço para eles
spectrogram-log-scale = Escala log
    .description = Dar o mesmo espaço a cada oitava, a leitura musical, em vez do espaçamento uniforme em Hz de um instrumento de laboratório
spectrogram-low-bound = Limite inferior
    .description = Base do eixo de frequência
spectrogram-section-picture = Imagem
spectrogram-speed = Velocidade
    .description = Com que rapidez a imagem rola, em colunas por segundo
spectrogram-preset-lab = Laboratório
spectrogram-preset-waterfall = Cascata
spectrogram-preset-ambient = Ambiente
spectrogram-preset-low-end = Graves

## Oscilloscope panel

oscilloscope-channels = Canais
    .description = Juntar em um só traço, sobrepor os dois, ou empilhar um quadro para cada
oscilloscope-channels-mono = Mono
oscilloscope-channels-overlay = Sobreposto
oscilloscope-channels-split = Separado
oscilloscope-fill = Preenchimento
    .description = Um preenchimento suave entre o traço e a linha central
oscilloscope-gain = Ganho
    .description = Escala vertical, para levar uma faixa baixa a um traço legível
oscilloscope-gradient-mode = Gradiente
    .description = Colorir o traço pela excursão: o gradiente do tema, as cores da capa com o tema da música, ou um par personalizado
oscilloscope-grid = Grade
    .description = Desenhar a retícula atrás do traço
oscilloscope-hold-on-pause = Segurar na pausa
    .description = Manter o quadro parado na pausa em vez de deixar o traço achatar
oscilloscope-line-width = Largura da linha
    .description = Com que largura o traço é desenhado
oscilloscope-persistence = Persistência
    .description = Por quanto tempo os quadros anteriores ficam visíveis atrás do traço, o efeito de persistência fosforescente
oscilloscope-section-trace = Traço
oscilloscope-trigger = Gatilho
    .description = Começar cada quadro onde o sinal cruza o nível do gatilho, para que material periódico fique parado. Altura trava no período da nota e volta para Subida quando nenhuma nota está clara
oscilloscope-trigger-falling = Descida
oscilloscope-trigger-level = Nível do gatilho
    .description = O nível em que o cruzamento é procurado
oscilloscope-trigger-off = Desligado
oscilloscope-trigger-pitch = Altura
oscilloscope-trigger-rising = Subida
oscilloscope-window = Janela
    .description = Quanto tempo o traço cobre ao longo do painel
oscilloscope-preset-phosphor = Fósforo
oscilloscope-preset-sweep = Varredura
oscilloscope-preset-zoom = Zoom
oscilloscope-preset-stereo = Estéreo

## Shader panel
shader-panel-enable = Ativar
shader-panel-inspect = Inspecionar
shader-panel-note-empty-body = Escolha um exemplo, ou aponte o painel para um arquivo .wgsl definindo fs_user(uv).
shader-panel-note-empty-title = Nenhum shader carregado.
shader-panel-note-missing-body = Este painel aponta para um shader que o espaço de trabalho não tem, então não há nada para rodar.
shader-panel-note-missing-title = { $name } não está nos shaders deste espaço de trabalho.
shader-panel-note-off-body = A fonte e os vínculos dela continuam aqui, só não estão rodando.
shader-panel-note-off-title = Este shader está desligado.
shader-panel-note-pending-body = Ele chegou com um layout ou um espaço de trabalho em vez de vir desta máquina, então fica desligado até você revisá-lo.
shader-panel-note-pending-title = Este shader ainda não foi lido.
shader-pending-origin-file = Diz ter vindo de { $path }
shader-pending-origin-inline = Não há arquivo por trás; a fonte veio com o layout
shader-pending-more-lines = { $count ->
    [one] ... mais { $count } linha
   *[other] ... mais { $count } linhas
}
shader-eject-name-taken = { $name } já tem { $count } cópias numeradas nos shaders deste espaço de trabalho
shader-eject-not-in-pool = { $name } não está nos shaders deste espaço de trabalho
shader-eject-failed = exportando: { $error }
shader-panel-pick = Escolher um shader
shader-panel-run-shader = Executar o shader
    .description = Desligado, a fonte, o marcador e os vínculos ficam no lugar e nada é pintado
shader-panel-section-routes = Rotas

## Editor de shaders

shader-edit-here = Editar
shader-editor-window-title = rox - Editor de shaders
shader-editor-target-screen = Shader da tela
shader-editor-target-backdrop = Shader de fundo
shader-editor-origin-pool = Um shader do workspace: aplicar alcança cada superfície que o usa
shader-editor-origin-pool-file = Um shader do workspace, com a cópia de trabalho em { $path }
shader-editor-origin-file = Vinculado a { $path }, que também é gravado ao aplicar
shader-editor-origin-inline = O código próprio desta superfície
shader-editor-apply = Aplicar
shader-editor-revert = Reverter
shader-editor-close = Fechar
shader-editor-hint-press = Pressione
shader-editor-hint-apply = para aplicar
shader-editor-status-unchecked = Nada para verificar ainda
shader-editor-status-ok = Compila
shader-editor-status-error = Este shader não compilou:
shader-editor-section-uniforms = Uniforms
shader-editor-section-textures = Texturas
shader-editor-section-slots = Slots
shader-editor-section-signals = Sinais
shader-editor-slot-unnamed = Slot { $n }
shader-editor-signals-empty = O pool ainda não tem sinais. Adicione alguns na janela Sinais e eles aparecem aqui com medidores ao vivo.
shader-editor-uniform-time = Segundos que o shader está rodando, congelado enquanto o feed estiver
shader-editor-uniform-delta = Segundos desde o último quadro, 0 no primeiro
shader-editor-uniform-resolution = A superfície em pixels do dispositivo
shader-editor-uniform-mouse = xy o cursor em pixels do dispositivo, z e w os botões
shader-editor-uniform-meta-0 = x volume, y posição na faixa, z tocando, w duração da faixa em segundos
shader-editor-uniform-meta-1 = x brilho da página, y tema claro, z presença do cursor, w forma do conteúdo
shader-editor-texture-screen = O que está sob a superfície neste quadro
shader-editor-texture-prev = O último quadro desta superfície, para rastros

## Genre grid panel
genre-grid-clear-picked = Limpar os gêneros escolhidos
genre-grid-desaturate = Dessaturar durante a reprodução
    .description = Deixar todos os blocos menos o do gênero tocando em tons de cinza; passar o mouse traz a cor de um bloco de volta
genre-grid-dim-while-playing = Escurecer durante a reprodução
    .description = Apagar todos os blocos menos o do gênero tocando; passar o mouse acende um bloco de novo
genre-grid-follow-description = Rolar até o gênero que está tocando sempre que a faixa muda
genre-grid-merge-many = Unificar { $count } gêneros em "{ $target }"
genre-grid-merge-one = Unificar "{ $source }" em "{ $target }"
genre-grid-pick-filters = Escolher filtra a biblioteca
    .description = Clicar num gênero restringe a ele todo painel que segue a busca compartilhada; desligado, o clique fica sendo uma seleção simples
genre-grid-play-genres = Reproduzir { $count } gêneros
genre-grid-resume-description = Deslizar de volta para o gênero que está tocando depois que você para de navegar
genre-grid-show-names = Mostrar nomes
    .description = Imprimir o gênero sob cada bloco em vez de só ao passar o mouse
genre-grid-smooth-description = Deslizar até o gênero em vez de saltar
genre-grid-tally = { $albums ->
    [one] { $albums } álbum
   *[other] { $albums } álbuns
}, { $tracks ->
    [one] { $tracks } faixa
   *[other] { $tracks } faixas
}
genre-grid-tile-face = Face do bloco
    .description = O que um bloco mostra: as capas dos álbuns do gênero, as capas banhadas na cor do próprio gênero, ou um cartão de cor chapada com o nome escrito nele
genre-grid-unmerge = { $count ->
    [one] Desfazer a unificação de { $count } valor
   *[other] Desfazer a unificação de { $count } valores
}
genre-grid-preset-spotlight = Destaque
genre-grid-preset-compact = Compacto
genre-grid-preset-browse = Explorar
genre-grid-preset-shelf = Estante
genre-grid-preset-cards = Cartões

## Artist grid panel
artist-grid-clear-picked = Limpar os artistas escolhidos
artist-grid-desaturate = Dessaturar durante a reprodução
    .description = Deixar todos os blocos menos o do artista tocando em tons de cinza; passar o mouse traz a cor de um bloco de volta
artist-grid-dim-while-playing = Escurecer durante a reprodução
    .description = Apagar todos os blocos menos o do artista tocando; passar o mouse acende um bloco de novo
artist-grid-follow-description = Rolar até o artista que está tocando sempre que a faixa muda
artist-grid-select-description = Selecionar o artista que está tocando e rolar até ele sempre que a faixa muda, para que uma lista que segue a seleção o mostre. Logo depois que você rola a grade, só seleciona
artist-grid-group-mode = Um bloco por
    .description = O artista do álbum creditado mantém os convidados de um disco no ato que o lançou; o artista da faixa dá a cada participação um bloco próprio
artist-grid-pick-filters = Escolher filtra a biblioteca
    .description = Clicar num artista restringe a ele todo painel que segue a busca compartilhada; desligado, o clique fica sendo uma seleção simples
artist-grid-play-artists = Reproduzir { $count } artistas
artist-grid-portraits = Retratos dos artistas
    .description = Mostrar a foto de cada artista, buscada uma vez por nome e guardada no disco; desligado, aparece a capa do primeiro álbum
artist-grid-resume-description = Deslizar de volta para o artista que está tocando depois que você para de navegar
artist-grid-section-grouping = Agrupamento
artist-grid-show-names = Mostrar nomes
    .description = Imprimir o artista sob cada bloco em vez de só ao passar o mouse
artist-grid-smooth-description = Deslizar até o artista em vez de saltar
artist-grid-tally = { $albums ->
    [one] { $albums } álbum
   *[other] { $albums } álbuns
}, { $tracks ->
    [one] { $tracks } faixa
   *[other] { $tracks } faixas
}
artist-grid-track-artist = Artista da faixa
artist-grid-preset-spotlight = Destaque
artist-grid-preset-compact = Compacto
artist-grid-preset-browse = Explorar
artist-grid-preset-shelf = Estante
artist-grid-preset-portraits = Retratos

## Wall panels
wall-dim-always = Sempre
    .description = Manter os blocos recuados mesmo quando nada toca; só um bloco sob o mouse aparece por inteiro
wall-dim-amount = Intensidade
    .description = Quanto os outros blocos apagam; 100% os esconde
wall-gap = Espaço
    .description = Espaço entre os blocos
wall-name-alignment = Alinhamento dos nomes
    .description = Alinhar as legendas sob seus blocos
wall-rounding = Arredondamento
    .description = Arredondar os cantos de cada bloco; 100% é um círculo
wall-section-picking = Escolha
wall-show-counts = Mostrar as contagens
    .description = A contagem de álbuns e faixas sob cada nome
wall-tile-size = Tamanho do bloco
    .description = A maior aresta dos blocos; as colunas dividem a largura do painel por igual

## Metadata panel
metadata-always-edit = Sempre editar
    .description = Mostra os campos de tags como entradas e salva o que foi digitado quando uma entrada perde o foco
metadata-copy-field = Copiar { $field }
metadata-cover-background = Capa ao fundo
    .description = A capa da faixa atrás dos campos
metadata-cover-opacity = Opacidade da capa
    .description = O quanto a capa aparece atrás dos campos
metadata-display = Exibição
    .description = A ficha com o título na frente, ou uma tabela plana de rótulo e valor a partir do topo
metadata-display-sheet = Ficha
metadata-display-table = Tabela
metadata-custom-add = Adicione uma tag pelo nome, como MOOD
metadata-custom-owned = { $name } é um dos campos do próprio painel. Marque-o na lista.
metadata-custom-shown = { $name } já está na lista.
metadata-edit-save = Salvar
metadata-edit-too-many = Faixas demais selecionadas para editar aqui ({ $count }). Use o editor de tags.
metadata-edit-tracks = Editando { $count } faixas
metadata-several-tracks = { $count } faixas selecionadas
metadata-field-album-artist-sort = Ordenação de artista do álbum
metadata-field-album-sort = Ordenação de álbum
metadata-field-artist-sort = Ordenação de artista
metadata-field-bit-depth = Profundidade de bits
metadata-field-bitrate = Bitrate
metadata-field-bookmarks = Marcadores
metadata-field-bpm-measured = { $bpm } (medido pelo rox)
metadata-field-codec = Codec
metadata-field-comment = Comentário
metadata-field-copies = Cópias
metadata-field-cover = Capa
metadata-field-source = Origem
metadata-source-local = Local
metadata-source-radio = Rádio
metadata-source-subsonic = Subsonic
metadata-source-unknown = Desconhecido
metadata-field-station = Estação
metadata-field-homepage = Site
metadata-field-disc = Disco
metadata-field-file = Arquivo
metadata-field-first-played = Primeira reprodução
metadata-field-folder = Pasta
metadata-field-gain-album = Ganho do álbum
metadata-field-gain-track = Ganho da faixa
metadata-field-last-played = Última reprodução
metadata-field-lastfm-listeners = Ouvintes globais
metadata-field-lastfm-loved = Favorita no Last.fm
metadata-field-lastfm-plays = Reproduções globais
metadata-field-lastfm-tags = Tags do Last.fm
metadata-field-lastfm-user-plays = Seus scrobbles
metadata-field-lyrics = Letra
metadata-field-mb-country = País de lançamento
metadata-field-mb-date = Lançado
metadata-field-mb-first-release = Primeiro lançamento
metadata-field-mb-isrc = ISRC
metadata-field-mb-label = Gravadora
metadata-field-missing = Faltando
metadata-field-rank = Posição na biblioteca
metadata-field-recent-plays = Reproduções (30 dias)
metadata-field-sample-rate = Taxa de amostragem
metadata-field-similar = Faixas parecidas
metadata-field-size = Tamanho
metadata-field-title-sort = Ordenação de título
metadata-field-track = Faixa
metadata-fields = Campos
    .description = Quais campos a ficha lista; um campo sem valor mostra n/d, e um nome de ordenação só aparece onde difere
metadata-find-online = Encontrar metadados online...
metadata-no-library = Sem biblioteca
metadata-romanize = Romanizar
metadata-romanize-needs-dictionary = Um nome em kanji precisa do dicionário japonês. Pegue-o em Configurações > Biblioteca.
metadata-romanize-sort-names = Romanizar os nomes de ordenação
metadata-row-borders-description = O fio de cabelo abaixo de cada linha da tabela
metadata-cover-embedded = Embutida, { $px }
metadata-cover-folder = { $file }, { $px }
metadata-hide-empty = Ocultar campos vazios
    .description = Omitir um campo ligado sem valor em vez de listá-lo como n/d
metadata-loved-no = Não
metadata-loved-yes = Sim
metadata-lyrics-plain = Só texto
metadata-lyrics-synced = Sincronizada
metadata-missing-none = Nada
metadata-rank-value = nº { $rank }
metadata-tags-scope-album = (tags do álbum)
metadata-tags-scope-artist = (tags do artista)
metadata-track-of = { $track } de { $total }
metadata-value-none = n/d
metadata-details = Detalhes
metadata-details-none = Nenhuma tag guardada
metadata-details-yes = Sim
metadata-details-no = Não
metadata-source = Fonte
    .description = Seguir o que está tocando ou selecionado, ou ler a biblioteca como um todo
metadata-stripes-description = Tingir uma linha da tabela sim, outra não
metadata-preset-tagging = Etiquetagem
metadata-preset-technical = Técnico
metadata-preset-listening = Audições
metadata-preset-minimal = Mínimo
metadata-preset-overview = Visão geral

## History panel
history-column-last-played = Tocada por último
history-live-plays-file = Toca a sua própria cópia desta música
history-live-plays-station = Toca a estação; a sua biblioteca não tem esta música
history-empty-never = Todas as faixas já foram tocadas
history-empty-recent = Nenhuma audição ainda
history-headings = Quebrar a lista recente em sequências de álbum; Expandido acrescenta a capa e os números
history-title = Histórico
history-view-most = Mais tocadas
history-view-never = Nunca tocadas
history-view-recent = Tocadas recentemente
history-view-recent-short = Recentes
history-play-from = Tocar de
history-unknown-row = Não está na sua biblioteca; clique duas vezes para tocar por um plugin
history-finding = Buscando { $title } em { $source }
history-not-found = { $source } não tem resultado para { $title }
history-find-failed = Não foi possível buscar em { $source }: { $reason }
history-no-plugins = Nenhum plugin em execução consegue buscar esta música
history-pick-plugin = Escolha um plugin em Tocar de, no menu desta linha
history-view-row = Visualização
    .description = Que recorte do registro de audições o painel mostra
history-preset-timeline = Linha do tempo
history-preset-charts = Paradas
history-preset-discover = Descobrir

## Folder tree panel
folder-tree-clear-scope = Limpar o escopo de pasta
folder-tree-collapse-all = Recolher tudo
folder-tree-collapse-branch = Recolher ramo
folder-tree-cover-art = Capa
    .description = Mostrar a capa do álbum no lugar do ícone da linha, em pastas ou em músicas
folder-tree-cover-folders = Pastas
folder-tree-cover-songs = Músicas
folder-tree-empty = Nenhuma pasta na biblioteca ainda
folder-tree-expand-branch = Expandir ramo
folder-tree-follow-description = Revelar a faixa que está tocando e rolar até ela sempre que muda
folder-tree-nonmatch-folders = Pastas sem correspondência
    .description = Esconder as pastas sem correspondência, ou deixá-las escurecidas
folder-tree-nonmatch-songs = Músicas sem correspondência
    .description = Dentro de uma pasta que corresponde, escurecer as músicas soltas ou escondê-las
folder-tree-play-folder = Reproduzir a pasta
folder-tree-play-songs = { $count ->
    [one] Reproduzir
   *[other] Reproduzir { $count } músicas
}
folder-tree-resume-description = Rolar de volta para a faixa que está tocando depois que você para de navegar
folder-tree-scope-to-folder = Restringir o filtro à pasta
folder-tree-smooth-description = Deslizar até a faixa em vez de saltar
folder-tree-stripes-description = Tingir uma linha sim, outra não, para que uma árvore profunda se leia melhor
folder-tree-title = Árvore
folder-tree-preset-covers = Capas
folder-tree-preset-search = Busca
folder-tree-preset-now-playing = Tocando agora

## Art panel
art-animated = Reproduz uma capa animada da pasta do álbum, como cover.gif, cover.webp ou cover.mp4. “Ao passar o ponteiro” reproduz a que está sob o ponteiro, “Sempre” também a que está à frente
art-animated-off = Não
art-animated-hover = Ao passar o ponteiro
art-animated-always = Sempre
art-always = Manter as capas recuadas mesmo quando nada toca; só uma capa sob o mouse aparece por inteiro
art-covers-section = Capas
art-desaturate = Deixar todas as capas menos a do álbum tocando em tons de cinza; passar o mouse traz a cor de uma capa de volta
art-dim-while-playing = Apagar todas as capas menos a do álbum tocando; passar o mouse acende uma capa de novo
art-disc-style = Estilo de disco
    .description = Estilizar cada capa como um CD ou como o rótulo de um disco de vinil
art-fill-panel = Preencher o painel
    .description = Dimensionar a capa central só pela altura do painel (pela largura quando vertical); as capas laterais passam da borda em vez de encolhê-la
art-follow-description = Centralizar o álbum que está tocando sempre que a faixa muda
art-glow = Brilho
    .description = Juntar a cor de destaque atrás da capa central; com a tintura da capa ligada, ela pega a cor do álbum que toca
art-label-position = Posição do rótulo
    .description = Onde fica a legenda do álbum: no topo, sob a capa, na borda inferior ou oculta
art-letter-rail = Barra de salto
    .description = Iniciais, anos ou estrelas na borda da estante, conforme a ordenação; um clique pula para o começo da marca
art-layout-section = Layout
art-perspective = Perspectiva
    .description = Girar as capas laterais no ângulo abaixo; desligado elas ficam planas e quadradas, o único modo em que o arredondamento das capas vale
art-recede = Luz da profundidade
    .description = O quanto a capa mais ao fundo fica iluminada; as capas entre ela e o centro dividem a distância por igual
art-spacing = Espaçamento das capas
    .description = A que distância da capa central fica a primeira de cada lado; passando da metade ela libera a capa central e deixa espaço
art-stride = Espaçamento da pilha
    .description = A distância entre as capas atrás da primeira; também define o quanto um arraste percorre por capa
art-visible = Capas visíveis
    .description = Quantas capas ficam de cada lado da central; a última some ao sair
art-tilt = Ângulo de giro
    .description = Quanto as capas laterais giram se afastando de você
art-reflections = Reflexos
    .description = Espelhar cada capa no chão abaixo da prateleira
art-resume-description = Centralizar o álbum que está tocando de novo depois que você para de navegar
art-shadows = Sombras
    .description = Uma sombra suave abaixo de cada capa
art-smooth-description = Deslizar até o álbum em vez de saltar
art-title = Carrossel de álbuns
art-vertical-layout = Layout vertical
    .description = Empilhar a prateleira como uma coluna que rola para cima e para baixo em vez de uma linha
art-preset-gallery = Galeria
art-preset-spotlight = Destaque
art-preset-browse = Explorar
art-preset-jukebox = Jukebox

## Playlists panel
playlists-art-description = O bloco de capa dos títulos expandidos
playlists-line-height-description = Uma linha de título; ela é desenhada dentro das linhas que o bloco já tem, então encolher uma linha abre espaço em vez de aumentar o bloco
playlists-meta-line = Linha de detalhes
playlists-meta-line-description = O que a segunda linha abaixo mostra, do mesmo jeito
playlists-name-line = Linha do nome
playlists-name-line-description = O que a primeira linha do título mostra, da esquerda para a direita; um espaçador ou divisor separa os lados
playlists-columns = Quais colunas de faixa aparecem ao lado do título
playlists-delete = Excluir playlist
playlists-delete-body = A playlist some e as faixas dela ficam na biblioteca.
playlists-delete-body-service = A playlist também é excluída em { $service }.
playlists-folder-delete = Excluir pasta
playlists-folder-delete-body = As playlists e pastas dela vão para "{ $folder }". Nenhuma playlist é excluída.
playlists-folder-delete-body-top = As playlists e pastas dela vão para o nível superior. Nenhuma playlist é excluída.
playlists-folder-delete-body-empty = A pasta está vazia.
playlists-refuse-foreign = "{ $name }" só aceita faixas de { $source }
playlists-refuse-long = "{ $name }" tem mais de { $count } faixas, além do que o rox envia ao serviço dela
playlists-refuse-not-offered = "{ $name }" não pode ser alterada desse jeito pelo rox
playlists-refuse-unread = "{ $name }" ainda não foi lida inteira do serviço dela, então as faixas não podem ser alteradas
playlists-refuse-failed = Uma alteração em "{ $name }" não chegou ao serviço dela, então as faixas só podem mudar depois que o rox a ler de novo
playlists-refuse-stale = A playlist mudou enquanto a alteração era feita, então nada foi alterado. Tente de novo.
playlists-refused-service = Não foi possível alterar "{ $name }" no serviço dela: { $reason }
playlists-refused-offline = Não foi possível falar com o plugin para alterar "{ $name }". O rox a lê de novo do serviço quando o plugin estiver rodando.
playlists-refused-moved = "{ $name }" não correspondia mais ao serviço dela, então o rox a leu de novo e não enviou a alteração. Faça-a de novo se ainda quiser.
playlists-edit-query = Editar consulta...
playlists-empty = Nenhuma playlist ainda, adicione faixas ou use Nova playlist
playlists-export-tooltip = Exportar playlist
playlists-headings = Quebrar as faixas de cada playlist em sequências de álbum; Expandido acrescenta a capa e os números
playlists-import-tooltip = Importar playlist
playlists-import = Importar playlist...
playlists-imported-fallback = Importada
playlists-new = Nova playlist...
playlists-new-smart = Nova playlist inteligente...
playlists-new-folder = Nova pasta...
playlists-move-to-folder = Mover para a pasta
playlists-cut = Recortar
playlists-paste = Colar
playlists-top-level = Nível superior
playlists-refuse-drag-out = Faixas de uma playlist inteligente não podem ser arrastadas para fora
playlists-refuse-edit-query = Edite a consulta para mudar o que uma playlist inteligente contém
playlists-refuse-smart-source = Uma playlist inteligente tira as faixas dela da consulta
playlists-remove = { $count ->
    [one] Remover da playlist
   *[other] Remover { $count } da playlist
}
playlists-rename = Renomear...
playlists-reverse-tooltip = Inverter a ordem
playlists-title = Playlists
playlists-preset-albums = Álbuns
playlists-preset-classic = Clássico
playlists-preset-covers = Capas
playlists-preset-minimal = Mínimo

## Queue panel
queue-clear = Limpar a fila
queue-empty = A fila está vazia
queue-end-stops = A reprodução para aqui: Continuar tocando está desativado.
queue-end-repeats = A fila recomeça do início: a repetição está ativada.
queue-end-repeats-track = A faixa atual se repete até você desativar a repetição.
queue-end-drawing = Continuar tocando está procurando mais faixas...
queue-end-list = Perto do fim, Continuar tocando adiciona as próximas da lista.
queue-end-random = Perto do fim, Continuar tocando adiciona mais faixas ao acaso.
queue-end-albums = Perto do fim, Continuar tocando adiciona mais álbuns.
queue-end-similar = Perto do fim, Continuar tocando adiciona faixas parecidas com aquela com que você começou.
queue-end-unplayed = Perto do fim, Continuar tocando adiciona mais faixas, primeiro as nunca tocadas.
queue-end-source = Perto do fim, Continuar tocando adiciona mais faixas da mesma fonte.
queue-headings = Quebrar a fila em sequências de álbum; Expandido acrescenta a capa e os números
queue-next = A seguir
queue-next-from = A seguir, de “{ $name }”
queue-next-about = Tocam quando as faixas que você pôs na fila terminarem. Tocar outra coisa substitui estas.
queue-next-refill = A seguir, de Continuar tocando
queue-next-refill-about = Adicionadas por Continuar tocando. Tocar outra coisa substitui estas.
queue-playing-row = Faixa tocando no topo
    .description = A faixa que está tocando fica acima da fila, marcada com um ícone de reprodução
queue-play-now = Tocar agora
queue-remove = { $count ->
    [one] Remover da fila
   *[other] Remover { $count } da fila
}
queue-upcoming-rows = Próximas faixas embaixo
    .description = O que toca depois da fila aparece embaixo dela, esmaecido
queue-title = Fila
queue-preset-albums = Álbuns
queue-preset-detailed = Detalhado
queue-widget-always-modal = Sempre abrir como modal
    .description = Abrir a fila num modal toda vez, em vez de pular para um painel de fila que já esteja aberto
queue-widget-clear-queue = Limpar a fila
queue-widget-more = +{ $count } a mais
queue-widget-open-on-click = Abrir a fila ao clicar
    .description = Clicar no widget para pular para um painel de fila aberto, ou abrir a fila numa janela quando não houver nenhum
queue-widget-section-click = Clique
queue-widget-title = Widget de fila
queue-widget-up-next = A seguir

## Biography panel
biography-active-between = Ativo de { $from } a { $to }
biography-active-since = Ativo desde { $from }
biography-background = Fundo
    .description = A fanart do artista atrás do texto, escurecida e esmaecendo em direção à base
biography-background-opacity = Opacidade do fundo
    .description = O quanto a fanart aparece atrás do texto
biography-bio-fill = A descrição preenche o espaço disponível
    .description = Esticar o texto da biografia para ocupar o espaço disponível
biography-cycle = Alternar imagens do cabeçalho
    .description = Percorrer o banner e a fanart do artista no cabeçalho com uma transição suave, e passar de uma para outra à mão com as setas que aparecem ao passar o mouse
biography-cycle-interval = Intervalo de alternância
    .description = Quanto tempo cada imagem do cabeçalho fica antes de a próxima surgir
biography-fill-width = Preencher a largura
    .description = Deixar um cabeçalho alto ocupar a largura inteira em vez de ficar limitado e centralizado
biography-flag = Bandeira do país
    .description = Mostrar o país como bandeira em vez do código de duas letras
biography-from-lastfm = Do Last.fm
biography-from-plugin = De { $plugin }
biography-header-banner = Banner
    .description = A faixa larga com o logo que o TheAudioDB guarda do artista, no cabeçalho
biography-header-blur = Ajustar com fundo desfocado
    .description = Com as proporções desligadas, encaixar a imagem inteira na faixa sobre uma versão desfocada dela mesma em vez de cortá-la
biography-header-fanart = Fanart
    .description = As fanarts 16:9 do artista do TheAudioDB, no cabeçalho
biography-header-height = Altura do cabeçalho
    .description = A altura da faixa do cabeçalho em px, e o teto para uma mantida nas próprias proporções
biography-header-image = Imagem do cabeçalho
    .description = O banner largo do artista no topo, ou o retrato quando não há banner
biography-header-overlay = Título sobre o cabeçalho
    .description = Colocar o nome, a origem e os anos sobre a base da imagem do cabeçalho em vez de abaixo dela
biography-hide-empty = Recolher sem biografia
    .description = Sem faixa, sem tag de artista ou se nada for encontrado, o painel não ocupa espaço, e os painéis ao redor se juntam
biography-keep-aspect = Manter a proporção
    .description = Mostrar o cabeçalho nas proporções dele em vez de cortá-lo para preencher uma faixa
biography-limit-bio = Limitar a altura da descrição
biography-listeners-count = { $count } ouvintes
biography-looking-up = Consultando { $name }
biography-min-height = Altura mínima da descrição
biography-name-source = Nome de
    .description = Qual tag nomeia o artista: o artista da faixa, ou o artista do álbum numa coletânea ou num disco cheio de convidados
biography-no-artist-tag = Sem tag de artista
biography-no-text = Nenhuma biografia registrada
biography-not-found = Nada encontrado para { $name }
biography-plays-count = { $count } reproduções
biography-profile = Origem e anos
    .description = O código do país e os anos em atividade, do TheAudioDB
biography-refresh = Atualizar
biography-seconds = { $count } s
biography-show-less = Mostrar menos
biography-show-more = Mostrar mais
biography-similar-artists = Artistas similares
    .description = Artistas relacionados pelos dados de audição, como chips: um clique abre a ficha deles, e uma lupa nos que a biblioteca tem os seleciona na busca
biography-similar-heading = Artistas similares
biography-stats = Números
    .description = Ouvintes e reproduções no Last.fm, abaixo do nome
biography-tags = Tags
    .description = As tags de gênero como uma fileira de chips
biography-title = Biografia
biography-top-tracks = Faixas mais tocadas
    .description = As faixas mais reproduzidas no Last.fm, um clique toca as que a biblioteca tem e o mais as coloca na fila
biography-top-tracks-count = Número de faixas
    .description = Quantas das faixas mais tocadas listar
biography-top-tracks-heading = Faixas mais tocadas
biography-preset-reader = Leitura
biography-preset-poster = Pôster
biography-preset-discover = Descobrir
biography-preset-compact = Compacto

## Status panel
status-count-albums = { $count ->
    [0] { $count } álbuns
    [one] 1 álbum
   *[other] { $count } álbuns
}
status-count-artists = { $count ->
    [0] { $count } artistas
    [one] 1 artista
   *[other] { $count } artistas
}
status-count-genres = { $count ->
    [0] { $count } gêneros
    [one] 1 gênero
   *[other] { $count } gêneros
}
status-count-plays = { $count ->
    [0] { $count } reproduções
    [one] 1 reprodução
   *[other] { $count } reproduções
}
status-count-selected = { $count ->
    [one] { $count } selecionada
   *[other] { $count } selecionadas
}
status-count-tracks = { $count ->
    [0] { $count } faixas
    [one] 1 faixa
   *[other] { $count } faixas
}
status-readouts = Leituras
    .description = Arraste ao longo da barra para reordenar; arraste entre as linhas, ou use o x e o mais de um chip, para esconder e mostrar
status-scope-selection = Seleção
status-title = Status

## Output panel
output-detail-badge = Selo
output-detail-compact = Compacto
output-detail-expanded = Expandido
output-detail-label = Detalhe
    .description = Selo deixa tudo num chip com o resto ao passar o mouse; compacto dá ao destaque uma linha própria, para uma tira ao longo de uma borda; expandido acrescenta os motivos ao lado, ou abaixo quando o painel é estreito demais
output-device-name = Nome do dispositivo
    .description = Nomear o dispositivo em uso no destaque; desligado, a linha fica com o modo, a taxa e o formato
output-file-rate = Taxa do arquivo
    .description = Confirmar a taxa do próprio arquivo que toca quando nada a está convertendo. Uma conversão é sinalizada de qualquer jeito, já que é disso que o alerta trata
output-mode-exclusive = Exclusivo
output-mode-shared = Compartilhado
output-no-output = Sem saída
output-nothing-playing = Nada tocando
output-pick-another-device = Escolha outro dispositivo, ou desligue o exclusivo
output-headline-numbers = { $rate } Hz, { $channels } can., { $format }
output-headline = { $mode }, { output-headline-numbers }
output-headline-device = { $mode } em { $device }, { output-headline-numbers }
output-fell-back-to-shared = Exclusivo caiu para Compartilhado: { $why }
output-replaygain-levelling = O ReplayGain está nivelando este arquivo em { $db } dB
output-replaygain-short = ReplayGain { $db } dB
output-rate-resampled = O arquivo em reprodução é de { $rate } Hz, reamostrado para chegar ao dispositivo
output-rate-resampled-short = Arquivo de { $rate } Hz reamostrado
output-rate-native = O arquivo em reprodução é de { $rate } Hz, então nada está reamostrando
output-rate-native-short = Arquivo de { $rate } Hz, sem reamostragem
output-start-track-hint = Comece uma faixa para ver o formato que o dispositivo aceitou
output-title = Saída

## Track columns
columns-album-artist-sort = Ordenação de artista do álbum
columns-album-sort = Ordenação de álbum
columns-artist-sort = Ordenação de artista
columns-bits = Bits
columns-bpm = BPM
columns-codec = Codec
columns-cover = Capa
columns-date = Data
columns-fav = Fav
columns-gain = Ganho
columns-kbps = Kbps
columns-khz = kHz
columns-name = Nome
columns-number = Número
columns-scanned = Escaneado
columns-similar = Similar
columns-source = Fonte
columns-title-sort = Ordenação de título

## Filter panel
filter-add-column = Adicionar coluna
filter-add-column-tooltip = Adicionar coluna
filter-add-button = Botão de adicionar coluna
    .description = Mostrar o botão de adicionar à direita das colunas; também é possível adicionar colunas pelo menu do painel
filter-all = Todos
filter-clear-filters = Limpar filtros
filter-clear-selection = Limpar seleção
filter-empty = Escolha um campo para começar a filtrar
filter-over-cap = { $count } a mais, busque para refinar
filter-remove-column = Remover coluna

## Query panel
search-chips-below = Abaixo
search-chips-inline = Na linha
search-filter-chips = Chips de filtro
    .description = Onde a caixa mostra os filtros em uso
search-placeholder = Consultar a biblioteca
search-placeholder-opens = Clique para buscar

## Playback panel
playback-buttons = Botões
    .description = Arraste ao longo da barra para reordenar; arraste entre as linhas, ou use o x e o mais de um chip, para esconder e mostrar
playback-continue-down-list = Continuar tocando, descendo a lista
playback-continue-off = Continuar tocando desligado
playback-continue-weighted = Continuar tocando, nunca tocadas primeiro
playback-crossfade-inside-albums = Dentro dos álbuns
playback-crossfade-off = Crossfade desligado
playback-crossfade-tip = Crossfade { $length }
playback-speed-normal = Velocidade normal
playback-speed-tip = Velocidade { $speed }
playback-speed-value = { $speed }x
playback-speed-keep-pitch = Manter o tom
playback-pitch = Tom { $pitch }
playback-speed-pitch-tip = Velocidade { $speed }, tom { $pitch }
playback-highlight-circle = Círculo
playback-highlight-square = Quadrado
playback-hold-draw = { $tip }. Segure para escolher o sorteio
playback-hold-length = { $tip }. Segure para escolher uma duração
playback-hold-speed = { $tip }. Segure para escolher uma velocidade
playback-ab-clear = Limpar A-B
playback-ab-set-a = Marcar A
playback-ab-set-b = Marcar B
playback-ab-tip-a = A em { $a }. Aperte de novo para marcar B
playback-ab-tip-looping = Repetindo de { $a } a { $b }
playback-ab-tip-off = Marque o início do trecho que você quer repetir
playback-hold-order = { $tip }. Segure para escolher uma ordem
playback-loop-off = Repetição desligada
playback-loop-queue = Repetir a fila
playback-loop-track = Repetir esta faixa
playback-pause = Pausar
playback-play-highlight = Destaque do play
    .description = O preenchimento de destaque do botão de play: um círculo, um quadrado suave, ou nenhum
playback-random-draws = Botão aleatório
    .description = O que o botão toca
playback-random-tip-random = Tocar uma faixa aleatória
playback-random-tip-similar = Tocar uma faixa parecida com esta
playback-seek-back-tip = 10 segundos para trás
playback-seek-forward-tip = 10 segundos para a frente
playback-shuffle-off = Embaralhar desligado
playback-shuffle-random = Embaralhar ligado, ordem aleatória
playback-shuffle-similar = Embaralhar ligado, ordem por semelhança
playback-shuffle-albums = Embaralhar ligado, ordem por álbuns
playback-stop-after-armed = Parar depois desta faixa, armado
playback-stop-after-tip = Parar depois desta faixa
playback-stop-tip = Parar e descarregar a faixa
playback-volume-tip-muted = Tirar o mudo, { $percent }%. Botão direito para a barra
playback-volume-tip-unmuted = Mudo, { $percent }%. Botão direito para a barra
playback-preset-minimal = Mínimo
playback-preset-practice = Prática
playback-preset-discovery = Descoberta

## Track info panel
track-info-color-output-chip = Colorir o chip da saída
    .description = Deixar o chip assumir cores de alerta quando a saída cai para o compartilhado ou reamostra. Desligado, ele fica sempre no mesmo tom discreto, e a nota ao passar o mouse continua explicando o estado
track-info-cycle-every = Alternar a cada
    .description = Quanto tempo cada linha fica antes da transição
track-info-cycle-rows = Alternar as linhas
    .description = Mostrar as linhas do arranjo uma de cada vez numa linha só, com transição entre elas; uma linha sozinha se lê como ela mesma
track-info-delay = Atraso
    .description = Quanto a linha descansa em cada ponta antes de se mover de novo
track-info-marquee = Letreiro
    .description = O que uma linha longa demais para o painel faz: rastejar e voltar, ou girar sem fim
track-info-next = A seguir: { $line }
track-info-opening = Abrindo { $title }
track-info-open-source = Abrir { $source }
track-info-open-library-settings = Abrir configurações da biblioteca
track-info-output-fallback = O dispositivo recusou a saída exclusiva, então a reprodução está passando pelo mixer compartilhado. O dispositivo informou: { $reason }
track-info-output-exclusive = Exclusivo { $rate } kHz { $format }
track-info-queue-finished = (fila terminada)
expr-problem-stray = caractere inesperado
expr-problem-unknown = nome desconhecido
expr-problem-arity = número de argumentos errado
expr-problem-unclosed = parêntese não fechado
expr-problem-ended = a expressão termina cedo demais
expr-problem-trailing = texto sobrando
expr-problem-too-deep = aninhado fundo demais
expr-problem-too-long = longo demais
track-info-output-resample-exclusive = Este arquivo é de { $source } kHz e a placa aceitou { $device } kHz, então cada amostra está sendo convertida na saída. O dispositivo não quis rodar na taxa do próprio arquivo.
track-info-output-resample-mixer = Este arquivo é de { $source } kHz e o mixer está rodando a { $device } kHz, então cada amostra está sendo convertida na saída. O modo exclusivo entregaria à placa a taxa do próprio arquivo.
track-info-output-resample-exclusive-stream = Esta transmissão é de { $source } kHz e a placa aceitou { $device } kHz, então cada amostra está sendo convertida na saída. O dispositivo não quis rodar na taxa da própria transmissão.
track-info-output-resample-mixer-stream = Esta transmissão é de { $source } kHz e o mixer está rodando a { $device } kHz, então cada amostra está sendo convertida na saída. O modo exclusivo entregaria à placa a taxa da própria transmissão.
track-info-overflow-loop = Girar
track-info-overflow-scroll = Rolar
track-info-queued-count = { $count } na fila
track-info-artist-scrobbles = Scrobbles do artista: { $count }
track-info-track-scrobbles = Scrobbles da faixa: { $count }
track-info-scrobble-style-text = Texto
track-info-scrobble-style-badge = Selo
track-info-scrobble-style-labelled = Selo com rótulo
track-info-badge-artist = Artista
track-info-badge-track = Faixa
track-info-row-size = Tamanho da linha { $number }
track-info-speed = Velocidade
    .description = A que velocidade a linha rasteja
track-info-text-size = Tamanho do texto
track-info-preset-ticker = Faixa
track-info-preset-stacked = Empilhado
track-info-preset-technical = Técnico
track-info-preset-rotating = Rotativo

## Playback failures

player-stream-refused = Faixa ignorada: { $reason }
player-stream-refused-by = Faixa de { $source } ignorada: { $reason }
player-refusal-short = { $source }: { $reason }
player-source-off = { $source } não está em execução
player-failed-skipped = Faixa ignorada: { $track }
player-failed-run = { $count ->
    [one] Não deu para abrir { $count } faixa
   *[other] Não deu para abrir { $count } faixas seguidas
}
player-failed-run-last = Parado em { $track }. { $reason }
player-failed-folder = Não dá para acessar { $folder }
player-failed-folder-stopped = Parado em { $track } até a pasta voltar.
player-failed-retry = Tentar de novo
player-why-missing = O arquivo está faltando.
player-why-unreachable = A pasta dele não está acessível.
player-why-denied = O rox não tem permissão para lê-lo.
player-why-unsupported = O rox não lê este formato.
player-why-damaged = O arquivo está danificado.
player-why-other = { $error }

## Seek panel
seek-ending = Fim
    .description = Contar o tempo que falta ou mostrar a duração completa
seek-ending-remaining = Restante
seek-ending-total = Total
seek-playhead = Cursor
    .description = Ocupar a altura inteira da barra, se colar à linha ou ficar oculto
seek-playhead-full = Cheio
seek-playhead-line = Linha
seek-playhead-max-height = Altura máxima do cursor
    .description = Limitar o cursor cheio, centralizado na linha; 0 preenche o painel
seek-playhead-off = Oculto
seek-playhead-width = Largura do cursor
    .description = A largura da marca de posição que se move
seek-precise = Relógios precisos
    .description = Mostra os milissegundos nos relógios, para sincronizar letras à mão
seek-rounding = Arredondamento
    .description = O raio dos cantos da linha, até virar uma pílula na metade da espessura
seek-scrobble-marker = Marca de scrobble
    .description = Uma linha fina onde a faixa conta como scrobble no Last.fm
seek-bookmarks = Marcadores
    .description = Os marcadores da faixa atual como setas sob a linha: clique para pular, clique direito para editar
seek-dash-length = Tamanho do traço
    .description = O tamanho de cada traço da entrada, com um vão do mesmo tamanho depois dele
seek-lead-in = Entrada do buffer
    .description = Como é desenhada a parte do buffer da estação que ainda não encheu, o trecho à esquerda da fita
seek-lead-in-dashed = Tracejada
seek-lead-in-faint = Fraca
seek-lead-in-hidden = Oculta
seek-lead-in-sweep = Varredura da entrada
    .description = Um degradê que percorre a parte que ainda não encheu, como em uma barra de carregamento
seek-section-live = Ao vivo
seek-thickness = Espessura
    .description = A altura da linha da faixa
seek-preset-hairline = Linha fina
seek-preset-stacked = Empilhado
seek-preset-pill = Pílula

## Volume panel
volume-hover-slider = Barra ao passar o mouse
    .description = Tirar a barra da linha e abri-la na vertical abaixo do alto-falante enquanto o ponteiro está sobre o alto-falante ou a porcentagem. Mostrar a barra na linha de novo desliga isto
volume-pieces = Peças
    .description = Arraste ao longo da barra para reordenar; arraste entre as linhas, ou use o x e o mais de um chip, para esconder e mostrar. Com a porcentagem escondida, a dica do alto-falante ou a barra ao passar o mouse a mostra. Mostrar a barra desliga “Barra ao passar o mouse”
volume-readout = Leitura
    .description = Mostrar o nível como porcentagem ou como o ganho em decibéis que ele aplica
volume-readout-decibels = Decibéis
volume-readout-percent = Porcentagem
volume-stretch = Esticar
    .description = Deixar a barra preencher o painel em vez de limitar a largura dela
volume-tip-mute = Mudo
volume-tip-mute-level = Mudo, { $level }
volume-tip-unmute = Tirar o mudo
volume-tip-unmute-level = Tirar o mudo, { $level }
volume-preset-fader = Fader
volume-preset-icon-only = Só ícone
volume-preset-hover = Barra suspensa

## Shared panel content
content-filter = Filtro
content-no-track = Nenhuma faixa
content-total-genres = Gêneros
content-total-time = Tempo total

## Shared panel chrome
panel-columns-description = Quais colunas de faixa aparecem
panel-headings = Títulos
panel-jump-to-playing = Ir para a faixa tocando
panel-menu-display = Exibição
panel-title-artists = Artistas
panel-title-genres = Gêneros
panel-title-oscilloscope = Osciloscópio
panel-title-playback = Reprodução
panel-title-seek = Posição
panel-title-shader = Shader
panel-title-spectrogram = Espectrograma
panel-title-spectrum = Espectro
panel-title-theme-toggle = Alternar tema
panel-title-track-info = Info da faixa
panel-title-volume = Volume
panel-title-vu = Medidor VU
panel-title-waveform = Forma de onda

## Everything else
choice-both = Ambos
choice-dim = Escurecer
choice-hide = Ocultar
composite-add-panel = Adicionar painel
composite-host-settings = Configurações de { $host }
composite-move-left = Mover para a esquerda
composite-move-right = Mover para a direita
composite-remove = Remover
composite-replace = Substituir
composite-replace-title = Substituir "{ $panel }"?
composite-replace-body = { $count ->
    [one] O painel dentro dele é removido junto.
   *[other] Os { $count } painéis dentro dele são removidos junto.
}
composite-remove-from = Remover de { $host }
composite-slot-main = Painel principal: { $panel }
composite-nesting-limit = Os arranjos se aninham no máximo { $limit } níveis
composite-kept = { $panel } está aninhado além de { $limit } arranjos, então não é mostrado. Ele fica salvo como estava.
group-panel-add-slot = Adicionar slot
group-panel-move-down = Mover para baixo
group-panel-move-up = Mover para cima
group-panel-remove-slot = Remover slot
group-panel-split = Divisão
    .description = Como o grupo divide o espaço entre seus painéis
group-panel-side-by-side = Lado a lado
group-panel-stacked = Empilhados
group-panel-show-titles = Mostrar títulos
    .description = Mostra o nome de cada painel renomeado como título acima dele
group-panel-title-action = O que um clique neste título faz
group-panel-titles-note = Só os painéis com nome próprio aparecem aqui. Para adicionar um, abra as configurações dele e preencha Nome em Aparência.
group-panel-split-side-by-side = Dividir lado a lado
group-panel-split-stacked = Dividir empilhado
group-panel-swap-panels = Trocar os painéis
group-panel-title = Grupo
navigation-active-mark = Marca ativa
    .description = Como a visão exibida se destaca: uma pílula preenchida, uma barra na borda ou só texto em negrito
navigation-add = Adicionar visão
navigation-add-command = Adicionar comando
navigation-add-divider = Adicionar divisor
navigation-add-end-slot = Adicionar espaço final
navigation-add-heading = Adicionar título
navigation-add-pins = Adicionar Fixados
navigation-add-playlists = Adicionar Playlists
navigation-back = Voltar
navigation-block-pins = Fixados
navigation-block-playlists = Playlists
navigation-case = Maiúsculas
    .description = Mostrar os nomes das entradas como escritos ou em maiúsculas
navigation-case-as-written = Como escrito
navigation-case-upper = Maiúsculas
navigation-col-icon = Ícone
navigation-col-name = Nome
navigation-col-shows = Mostra
navigation-col-shows-tip = A contagem ao lado de uma visão, ou a lista sob um título
navigation-col-strip = Na faixa
navigation-command = Comando
navigation-count-albums = Álbuns
navigation-count-artists = Artistas
navigation-count-genres = Gêneros
navigation-count-none = Nenhum
navigation-count-playlists = Playlists
navigation-count-tracks = Faixas
navigation-counts = Contagens
    .description = Mostrar ao lado de cada visão no trilho a contagem que ela indica
navigation-divider = Divisor
navigation-edge = Borda da faixa
    .description = A borda onde fica a faixa de visões. Um lado desenha um trilho, em cima ou embaixo uma fileira de abas, e Nenhum deixa as visões para os comandos
navigation-edge-none = Nenhum
navigation-end-size = Tamanho do espaço final
    .description = Até onde o espaço final vai ao longo da faixa; 0 o ajusta ao painel
navigation-entry-count = Contagem
navigation-entry-hide = Ocultar da faixa
navigation-entry-icon = Trocar ícone
navigation-entry-move-down = Mover para baixo
navigation-entry-move-up = Mover para cima
navigation-entry-remove = Remover
navigation-entry-rename = Renomear
navigation-fold = Recolher em ícones
navigation-fold-below = Recolher abaixo de
    .description = Abaixo desta largura o trilho aparece em ícones sem mudar Recolhido; 0 nunca o recolhe
navigation-fold-button = Botão de recolher
    .description = Mostrar o botão no topo do trilho que o recolhe em ícones
navigation-folded = Recolhido
    .description = Desenhar o trilho só com ícones, com cada nome numa dica
navigation-forward = Avançar
navigation-heading = Título
navigation-heading-plus = Um + ao lado cria uma playlist
navigation-icon-own = Ícone de { $plugin }
navigation-kind-command = Comando: { $command }
navigation-mark-bar = Barra
navigation-mark-pill = Pílula
navigation-mark-text = Negrito
navigation-more = Mais visões
navigation-pin = Fixar na navegação
navigation-pin-album = Álbum
navigation-pin-artist = Artista
navigation-pin-missing = Fora da biblioteca
navigation-pin-missing-playlist = Playlist ausente
navigation-pin-playlist = Playlist
navigation-pins-empty = Clique com o botão direito em um álbum, artista ou playlist para fixar.
navigation-rail-width = Largura do trilho
    .description = A largura do trilho quando não está recolhido
navigation-section-views = Visões
navigation-show-on-strip = Mostrar na faixa
navigation-show-view = Mostrar visão
navigation-slot-end = Espaço final: { $panel }
navigation-step-buttons = Voltar e avançar
    .description = Mostrar os botões que voltam e avançam pelas visões mostradas
navigation-title = Navegação
navigation-unfold = Mostrar nomes
navigation-unpin = Desafixar
navigation-views-intro = Cada linha é uma entrada da faixa, na ordem dela. Clique com o botão direito na faixa para adicionar, mover ou remover entradas.
overlay-dim = Escurecer
    .description = O quanto o painel principal escurece sob o overlay revelado
overlay-title = Overlay
overlay-toggle = Alternar o overlay
overlay-slot-overlay = Painel do overlay: { $panel }
shader-confirm-hint-after = alterna o shader de qualquer lugar.
shader-confirm-hint-before = Um shader pode deixar as janelas difíceis de usar. Reverter ou fechar esta janela devolve tudo como estava.
shader-confirm-keep = Manter
shader-confirm-question = Manter este shader de tela?
shader-confirm-revert = Reverter
shader-confirm-window-title = rox - Shader de overlay
slide-add = Adicionar slide
slide-next = Próximo slide
slide-previous = Slide anterior
slide-title = Slide
theme-toggle-to-dark = Mudar para o tema escuro
theme-toggle-to-light = Mudar para o tema claro
transport-favourite-add = Adicionar aos favoritos
transport-favourite-half-here = Favorito aqui, mas não no serviço do plugin. Clique para adicionar lá
transport-favourite-half-there = Favorito no serviço do plugin, mas não aqui. Clique para adicionar aqui
transport-favourite-nothing = Nada para favoritar
transport-favourite-remove = Remover dos favoritos
transport-live = AO VIVO
transport-live-opening = Conectando à estação
transport-opening-track = Abrindo a faixa
transport-waiting-disk = Aguardando o disco
transport-live-reconnecting = A transmissão caiu; reconectando
transport-live-dropped = A transmissão sumiu
transport-live-jump = Ir para o ao vivo
transport-pieces = Peças
    .description = Arraste ao longo de uma linha para reordenar e entre as linhas para mover; o x e o mais de um chip escondem e mostram

## Stragglers picked up in the final sweep

duplicates-scanning = Escaneando
duplicates-section = Duplicatas
about-copyright = Copyright © 2026
signal-name-placeholder = Nome do sinal
signal-add = Adicionar sinal
panel-approve = Aprovar
panel-turn-off = Desligar
shader-from-file = De um arquivo...
arrange-add-row = Adicionar linha
smart-playlist-name-placeholder = Nome da playlist
smart-playlist-name-to-save = Dê um nome à playlist para salvá-la
panel-new-playlist = Nova playlist...
panel-edit-tags = Editar tags...
panel-edit-cover = Editar capa...
panel-rename-files = Renomear arquivos...
panel-convert = Converter...
panel-catalog-drag-anchor = Âncora de arraste
panel-catalog-spacer = Espaçador

## Duration and worker phrasing

pace-under-a-minute = menos de um minuto
pace-minutes = { $count ->
    [one] cerca de um minuto
   *[other] cerca de { $count } minutos
}
pace-hours = { $count ->
    [one] cerca de uma hora
   *[other] cerca de { $count } horas
}
pace-half-hours = cerca de { $value } horas
pace-days = { $count ->
    [one] cerca de um dia
   *[other] cerca de { $count } dias
}
pace-workers = { $count ->
    [one] { $count } processo
   *[other] { $count } processos
}
tasks-rest-takes = , o resto leva { $estimate }
tasks-measuring-takes = , medi-las leva { $estimate }
tasks-working-out-takes = , descobri-las leva { $estimate }
tasks-time-left = , faltando { $left }
tasks-failed-suffix = ({ $count } com falha)
tasks-file-suffix = - { $file }
tasks-no-beat-suffix = ({ $count } sem batida clara)
tasks-estimate-at-workers = ({ tasks-estimate-at })

## Panel vanity names

panel-title-art-view = Vista das capas
panel-title-artist-grid = Grade de artistas
panel-title-genre-grid = Grade de gêneros
panel-title-biography = Biografia
panel-title-cover-art = Capa
panel-title-drag-anchor = Âncora de arraste
panel-title-drawer = Gaveta
panel-title-eq-widget = Widget de EQ
panel-title-filter = Filtro
panel-title-folder-tree = Árvore de pastas
panel-title-group = Grupo
panel-title-history = Histórico
panel-title-lyrics = Letra
panel-title-menu = Menu
panel-title-metadata = Metadados
panel-title-output = Saída
panel-title-overlay = Overlay
panel-title-playlists = Playlists
panel-title-popover = Popover
panel-title-queue = Fila
panel-title-queue-widget = Widget de fila
panel-title-canvas = Canvas
panel-title-search = Consulta
panel-title-slide = Slide
panel-title-spacer = Espaçador
panel-title-stats-widget = Widget de estatísticas
panel-title-vu-meter = Medidor VU
panel-title-window-controls = Controles de janela

## Relative time and the output headline

ago-just-now = agora mesmo
ago-minutes = há { $count } min
ago-hours = há { $count } h
ago-days = há { $count } d
ago-weeks = há { $count } sem
ago-years = há { $count } a

span-seconds = { $count ->
    [one] { $count } segundo
   *[other] { $count } segundos
}
span-minutes = { $count ->
    [one] { $count } minuto
   *[other] { $count } minutos
}
span-hours = { $count ->
    [one] { $count } hora
   *[other] { $count } horas
}
span-days = { $count ->
    [one] { $count } dia
   *[other] { $count } dias
}
span-weeks = { $count ->
    [one] { $count } semana
   *[other] { $count } semanas
}
span-months = { $count ->
    [one] { $count } mês
   *[other] { $count } meses
}
span-years = { $count ->
    [one] { $count } ano
   *[other] { $count } anos
}
span-pair = { $first }, { $second }
unit-percent = { $value }%
unit-hz = Hz
unit-khz = kHz

settings-audio-output-headline = { $mode }{ $note } em { $device }, { $rate } Hz, { $channels } can., { $format }
settings-audio-output-experimental =  (experimental)

## ML model catalog

settings-mlmodels-description = { $summary }. { $dim } valores por faixa. { $licence }
settings-mlmodels-on-disk = , { $size } no disco
settings-mlmodels-to-download = , { $size } para baixar
model-summary-dsp-timbre-1 = Interno, sem download. Um resumo da energia por banda, da forma espectral e da taxa de ataques de cada faixa. Grosseiro ao lado de uma rede treinada, mas não precisa de nada e roda em qualquer lugar
model-summary-panns-cnn10 = Uma rede convolucional treinada no AudioSet para reconhecer o que um som é. A descrição de 512 valores que ela faz de uma faixa é muito mais rica que o esboço interno, ao custo de um download de 24 MB e de uma análise mais lenta
dictionary-summary-lindera-ipadic = O dicionário japonês por trás das leituras dos kanji. Sem ele, kana e hangul continuam sendo romanizados e o chinês continua sendo lido como pinyin, mas um título em kanji é pulado

## Shipped workspaces

workspace-shipped-default = (Padrão)
workspace-shipped-default-blurb = A cara do rox recém-instalado: superfícies translúcidas sobre a área de trabalho, sem moldura de janela, sem tintura pelas capas. O ponto de partida do qual todo outro visual aqui se afasta.
workspace-shipped-catrox-blurb = O skin de foobar2000 que começou tudo, reconstruído: uma renderização circular da capa como CD, os campos de metadados descendo à esquerda e faixas agrupadas por álbum com pontos de avaliação.
workspace-shipped-critters-blurb = O aplicativo inteiro como uma impressão de 1 bit: um dither ordenado sobre cada superfície, tons que esmagam com o sub-grave, e uma parede de ruído que se contorce com a música. Inspirado em Critters for Sale.
workspace-shipped-diffuse-blurb = Só o álbum que está tocando: a capa e o cartão de reprodução como um grupo só preenchendo a janela, superfícies transparentes sobre o fundo, sem costuras. A biblioteca, a fila e a letra esperam numa gaveta na borda direita, deslizando sobre a música quando o mouse passa pela alça. Monocromático, então a cor vem das capas.
workspace-shipped-evergreen-blurb = Uma barra de visões à esquerda, a faixa tocando embaixo e uma coluna à direita para a capa, a letra ou a fila. Verde profundo, e cada capa tinge as superfícies e o destaque com a sua cor.
workspace-shipped-foobar-blurb = O layout com o qual este projeto inteiro discute. Painéis opacos, colunas de filtro por artista e álbum, uma tabela de faixas densa, e a barra de menus exatamente onde ela sempre esteve.
workspace-shipped-llama-winamp-blurb = O Winamp do jeito que ele era: um player chanfrado com uma faixa de equalizador e uma playlist encaixadas embaixo, numa skin de pixels desenhada à mão. PL guarda a playlist, uma janela larga a encaixa ao lado, e o layout mini é uma única linha.
workspace-shipped-metro-blurb = Painéis planos e linhas folgadas em Segoe UI, com a tintura pelas capas ligada para que a paleta inteira siga a capa que estiver tocando.
workspace-shipped-phosphor-blurb = Monoespaçado em tudo. Consolas, verde no preto, sem capa na busca: um terminal que por acaso toca música.

## Milkdrop panel

panel-title-milkdrop = Milkdrop
milkdrop-presets = Presets
milkdrop-built-in = rox - internos
milkdrop-tuning = Ajustes
milkdrop-roots = Pastas de presets
milkdrop-roots-col-folder = Pasta
milkdrop-add-root = Adicionar pasta
milkdrop-remove-root-tip = Tira a pasta desta lista e deixa os arquivos dela no disco.
milkdrop-roots-note = Todos os painéis Milkdrop e o fundo leem os presets destas pastas.
milkdrop-root-builtin = Pasta própria do rox
milkdrop-root-missing = Pasta não encontrada
milkdrop-open-root = Abrir
milkdrop-manage-folders = Gerenciar pastas...
milkdrop-filter-presets = Filtrar presets
milkdrop-preset-count = { $count } de { $total } presets
milkdrop-locked = Travar o preset
    .description = Ficar neste: sem troca por tempo, sem corte na batida
milkdrop-duration = Duração do preset
    .description = Quanto tempo um preset segura antes do próximo entrar
milkdrop-beat-sensitivity = Sensibilidade à batida
    .description = Com que facilidade o projectM conta algo como batida. Uma mixagem baixa pede mais do que uma alta
milkdrop-hard-cuts = Cortes secos
    .description = Deixar uma batida forte o bastante cortar direto para o próximo preset
milkdrop-fps = Taxa de quadros máxima
    .description = O que a thread de render busca. 30 corta pela metade o custo de ler cada quadro de volta
milkdrop-scale = Escala de render
    .description = Renderizar abaixo do tamanho do painel e ampliar. Custa nitidez e economiza a mesma fração da leitura
milkdrop-tint = Cor do álbum
    .description = Gira os tons do visual na direção da capa da faixa que está tocando. Zero deixa as cores do preset como estão
milkdrop-fade-duration = Duração do fade
milkdrop-idle = Em repouso
    .description = O que o visual faz enquanto a reprodução está pausada ou parada. Segurar mantém um quadro parado na tela, mesmo antes da primeira reprodução. Fade leva ao fundo do painel e traz de volta ao tocar
milkdrop-idle-hold = Segurar
milkdrop-idle-fade = Fade
milkdrop-run-focused = Continuar com foco
    .description = O visual continua se mexendo enquanto o painel tiver foco, tocando ou não. Desligado, um quadro segurado fica parado mesmo com o painel em foco
milkdrop-show-name = Mostrar o nome do preset
    .description = Mostrar o nome do preset no canto por alguns segundos quando ele muda
milkdrop-next = Próximo preset
milkdrop-previous = Preset anterior
milkdrop-random = Preset aleatório
milkdrop-open-folder = Abrir a pasta de presets
milkdrop-rescan = Reanalisar
milkdrop-rotation = Rotação
    .description = Quais presets Próximo, Anterior e a troca por tempo percorrem
milkdrop-rotation-all = Todos os presets
milkdrop-empty = Nenhum preset encontrado.
    .description = Coloque um pacote na pasta abaixo e clique em Reanalisar. Estes são os três que valem a pena, todos em projectM-visualizer no GitHub.
milkdrop-packs-hint = Solte os pacotes de presets aqui. Os três que valem a pena são presets-cream-of-the-crop, presets-milkdrop-original e presets-milkdrop-texture-pack, todos no GitHub sob projectM-visualizer.
milkdrop-get-more = Obter mais presets
milkdrop-get-more-unpack = Descompacte um na pasta de presets
milkdrop-get-more-where = Pacotes no GitHub
milkdrop-packs-title = Presets para a pasta própria do rox
milkdrop-no-gl = O Milkdrop não conseguiu iniciar.
milkdrop-still-starting = O Milkdrop ainda está iniciando.
milkdrop-still-starting-detail = Aguardando um contexto OpenGL do driver gráfico.
milkdrop-no-frames = O Milkdrop está rodando, mas nenhum quadro chegou.
milkdrop-no-frames-detail = Renderizando em { $renderer }, { $version }. Os detalhes estão no console.
milkdrop-favorite = Preset favorito
milkdrop-favorite-short = Favoritar
milkdrop-favorited = Favoritado
milkdrop-favorites-only = Só favoritos
milkdrop-rotation-favorites = Favoritos ({ $count })
milkdrop-no-favorites = Nada foi marcado ainda, então isto embaralha a biblioteca inteira. Marque um preset na lista, no menu do painel ou na linha Em exibição.
milkdrop-reveal = Mostrar preset na pasta
milkdrop-reveal-short = Mostrar
milkdrop-current = Em exibição
milkdrop-no-preset = Nada carregado ainda
milkdrop-color = Cores
    .description = Preset mantém as cores do arquivo. Paleta as repinta com o destaque e o realce do tema, e com as cores da capa quando há tema por música. Capa as repinta com as cores da capa que está tocando, com ou sem tema por música. As duas deixam a cor do álbum de fora
milkdrop-color-preset = Preset
milkdrop-color-palette = Paleta
milkdrop-color-cover = Capa
milkdrop-ground = Fundo
    .description = Tema põe o visual sobre o fundo do tema e o imprime como tinta no tema claro. Escuro mantém o fundo escuro do preset, seja qual for o tema
milkdrop-ground-theme = Tema
milkdrop-ground-dark = Escuro
milkdrop-name-always = Manter o nome na tela
    .description = Manter o nome na tela o tempo todo em vez de alguns segundos
milkdrop-flip-horizontal = Inverter horizontalmente
    .description = Espelha o visual da esquerda para a direita
milkdrop-flip-vertical = Inverter verticalmente
    .description = Espelha o visual de cima para baixo
milkdrop-choose = Escolher preset
milkdrop-picker-title = Escolher preset
milkdrop-picker-backdrop = Fundo
milkdrop-picker-host = Escolhendo para { $host }
milkdrop-view-tree = Árvore
milkdrop-view-grid = Grade
milkdrop-nested = Aninhado
milkdrop-locate-current = Ir para o ativo
milkdrop-load-preset = Carregar preset
milkdrop-unfavorite = Remover dos favoritos
milkdrop-reveal-folder = Mostrar pasta
milkdrop-show-controls = Mostrar controles
    .description = Anterior, Próximo, Aleatório e a estrela de favorito sobre a visualização enquanto o ponteiro está no painel
milkdrop-show-frame-rate = Mostrar taxa de quadros
    .description = Quadros por segundo no canto do painel, ao lado da taxa que ele busca e da que a thread de render alcança
milkdrop-frame-rate-detail = renderizados { $made } de { $target } fps
milkdrop-preset-ambient = Ambiente
milkdrop-preset-party = Festa
milkdrop-preset-browse = Explorar
milkdrop-preset-low-power = Economia
milkdrop-skipped = { $count ->
    [one] { $count } arquivo nas suas pastas de presets não é um preset que o rox consegue tocar: { $kinds }
   *[other] { $count } arquivos nas suas pastas de presets não são presets que o rox consegue tocar: { $kinds }
}
milkdrop-skipped-archive = Descompacte um arquivo compactado na pasta para listar os presets que ele contém.
milkdrop-empty-picker = O rox toca presets do Milkdrop, que são arquivos .milk. Coloque-os na pasta de presets, soltos ou em pastas próprias, ou adicione uma pasta onde você já os guarda. Eles aparecem na lista quando você volta para esta janela.
milkdrop-scanning = Procurando presets
milkdrop-preset-failed = { $name } não carregou
milkdrop-preset-missing = O arquivo não está mais na pasta dele.
milkdrop-empty-panel = Ainda não há presets. Clique para adicionar.
milkdrop-note-warp = O shader de warp dele não compilou, então ele roda sem.
milkdrop-note-composite = O shader de composição dele não compilou, então ele roda com um simples.
milkdrop-note-texture = { $count ->
    [one] Ele usa uma textura chamada { $names } que não está na sua pasta de texturas.
   *[other] Ele usa texturas chamadas { $names } que não estão na sua pasta de texturas.
}
milkdrop-note-texture-where = O rox procura em { $folder } e em qualquer pasta chamada textures dentro das suas pastas de presets um arquivo .jpg, .png, .bmp, .tga ou .dds com esse nome.
milkdrop-open-textures = Abrir a pasta de texturas

## Source tree

panel-catalog-source-tree = Árvore de fontes
panel-title-source-tree = Árvore de fontes
source-tree-source = Fonte
    .description = A fonte de plugin que a árvore lista. Escolher um nó mostra a página dele num painel Fontes externas da mesma fonte.
source-tree-node-failed = Não foi possível abrir
source-tree-reload = Recarregar
source-tree-title = Árvore de { $source }
source-tree-cut = A árvore para em { $count } nós, então o resto não aparece

## Source browser

panel-catalog-source-browser = Fontes externas
panel-title-source-browser = Fontes externas
source-browser-title = Fontes externas
source-browser-search = Buscar
source-browser-home = Início
source-browser-show-home = Mostrar a página inicial
    .description = Mostra a página inicial da fonte abaixo das suas coleções e outros lugares, sem um clique a mais. Desligado, ela fica como mais um item da lista.
source-browser-show-notice = Mostrar o aviso da fonte
    .description = A linha que um plugin põe sobre as suas páginas para dizer algo sobre elas. Desligado, ela some. Um aviso que pede uma configuração, ou sozinho numa página vazia, aparece mesmo assim.
source-browser-hide-notice = Ocultar
source-browser-results = Resultados para { $query }
source-browser-empty = Nada aqui
source-browser-pick = Escolha uma fonte
source-browser-no-sources = Nenhuma fonte de plugin está rodando.
source-browser-failed = { $source } não respondeu
source-browser-plugins-off = Os plugins estão desligados
source-browser-switched-off = { $source } está desligado
source-browser-changed = { $source } mudou no disco. Ligue-o de novo para aprovar a mudança
source-browser-missing = { $source } não está mais na pasta de plugins
source-browser-cant-load = { $source } não carrega. A página Plugins diz por quê
source-browser-stopped = { $source } parou depois de travar várias vezes. Desligue e ligue de novo
source-browser-open-plugins = Abrir Plugins
source-browser-open-link = Abrir link
source-browser-jump-to-playing = Ir para a faixa tocando
source-browser-go-to = Ir para
source-browser-go-to-album = Álbum
source-browser-go-to-artist = Artista
source-browser-similar-failed = Não foi possível tocar algo parecido com { $title }
source-browser-now-playing = Tocando agora
source-browser-up-next = A seguir
source-browser-sorted-first = As primeiras { $count } linhas ordenadas
source-browser-node-empty = Não contém faixas
source-browser-pick-failed = Não foi possível preparar estas faixas para tocar
source-browser-add-to-library = Adicionar à biblioteca
source-browser-remove-from-library = Remover da biblioteca
panel-stop-keeping = Deixar de manter { $title }
panel-stop-keeping-failed = Não foi possível deixar de manter { $title }
source-browser-save-failed = Não foi possível adicionar estas faixas à biblioteca
source-browser-unsave-failed = Não foi possível remover estas faixas da biblioteca
source-browser-sync-failed = Não foi possível sincronizar { $title }
source-browser-sync = Manter na biblioteca. As faixas entram na sua biblioteca e acompanham as mudanças
source-browser-synced = Mantido na biblioteca. Clique para deixar de manter
source-browser-library = Biblioteca
source-browser-library-kept = Coleções mantidas
source-browser-library-added = Adicionadas uma a uma
source-browser-library-empty = Ainda não há nada de { $source } na biblioteca. Mantenha uma coleção ou adicione faixas para vê-las aqui
source-browser-track-save = Adicionar à biblioteca
source-browser-track-saved = Na biblioteca. Clique para tirar
source-browser-track-kept = Na biblioteca como parte de uma coleção mantida
source-browser-members = { $count ->
    [one] { $count } faixa
   *[other] { $count } faixas
}
source-browser-play = Reproduzir
source-browser-play-count = Reproduzir { $count } faixas
lastfm-import-blocked-running = Já há uma importação em andamento
lastfm-import-blocked-no-key = Esta compilação não tem chave de API para consultar
lastfm-no-key = O Last.fm precisa de uma chave de API e esta compilação não tem nenhuma. Adicione a sua nas Configurações, em Integrações.
lastfm-import-blocked-no-account = Conecte primeiro uma conta do Last.fm

## Canvas

canvas-panel-title = Canvas
canvas-tree-grid = Grade, { $name }
canvas-image-missing = Imagem ausente: { $asset }
canvas-inspector-title = Canvas
canvas-inspector-toggle = Mostrar ou ocultar o inspetor
canvas-inspector-items = Itens
canvas-menu-section-items = Itens do canvas
canvas-menu-image = Imagem
canvas-menu-text = Texto
canvas-menu-shader = Shader
canvas-menu-target = Alvo de renderização
canvas-menu-empty-grid = Grade vazia
canvas-menu-group = Grupo
canvas-menu-objects = Objetos
canvas-menu-add = Adicionar
canvas-menu-show-inspector = Mostrar inspetor
canvas-menu-select-all = Selecionar tudo
canvas-menu-items-selected = { $count ->
    [one] { $count } item
   *[other] { $count } itens
}
canvas-menu-panel = Painel { $panel }
canvas-menu-change-panel = Trocar painel
canvas-menu-choose-panel = Escolher painel
canvas-menu-add-tab = Adicionar aba
canvas-menu-change-image = Trocar imagem
canvas-menu-edit-text = Editar texto
canvas-menu-renderer = Renderizador
canvas-menu-rename = Renomear
canvas-menu-hide = Ocultar
canvas-menu-show = Mostrar
canvas-menu-lock = Bloquear
canvas-menu-unlock = Desbloquear
canvas-menu-arrange = Organizar
canvas-menu-export-object = Exportar objeto...
canvas-menu-canvas-panel = Painel do canvas
canvas-menu-edit-canvas = Editar canvas
canvas-new-grid = Grade
canvas-new-group = Grupo
canvas-new-shader = Shader
canvas-new-text = Texto
canvas-inspector-add = Adicionar ao canvas
canvas-inspector-panel = Painel do canvas
canvas-grid-panels = Painéis
canvas-grid-panels-menu = Menu do painel
canvas-grid-empty = Nenhum painel ainda
canvas-add-file = Adicionar arquivo...
canvas-add-image-failed = Não foi possível adicionar a imagem
canvas-add-image-not-image = Esse arquivo não é uma imagem que o rox consiga mostrar.
canvas-stage = Palco
canvas-stage-size = Tamanho
canvas-stage-fit = Ajuste
canvas-fit-anchor = Ancorado
canvas-fit-contain = Conter
canvas-fit-cover = Cobrir
canvas-camera = Câmera
canvas-camera-fov = Campo de visão
canvas-camera-parallax = Paralaxe
canvas-signals = Sinais
canvas-idle = Quando a música para
    .description = Pausada, parada ou no fim da fila. Repouso devolve cada item aos próprios ajustes. Manter deixa cada um onde a música o deixou.
canvas-idle-rest = Repouso
canvas-idle-hold = Manter
canvas-item-anchor = Âncora
    .description = O ponto do item que fica parado quando o palco muda de tamanho. Arraste a marca ou uma alça com Ctrl para mover a âncora. O item continua onde está.
canvas-item-width = Largura
canvas-item-height = Altura
canvas-length-units = Unidades
canvas-length-percent = Porcentagem
canvas-item-rotation-x = Rotação X
canvas-item-rotation-y = Rotação Y
canvas-item-rotation-z = Rotação Z
canvas-item-scale = Escala
canvas-item-pivot = Pivô
    .description = O ponto em torno do qual o item gira e muda de escala. Arraste o anel para movê-lo. O item continua onde está. Com Shift, ele se encaixa num canto, numa borda ou no meio.
canvas-item-pivot-x = Pivô X
canvas-item-pivot-y = Pivô Y
canvas-item-pivot-centre = Centro
canvas-item-opacity = Opacidade
canvas-item-flat-note = Os painéis ao vivo não giram nem mudam de escala, porque o rox os desenha como interface normal. O tamanho muda em Tamanho.
canvas-bring-forward = Avançar uma camada
canvas-send-back = Recuar uma camada
canvas-order = Ordem
canvas-bring-to-front = Trazer para o topo
canvas-send-to-back = Enviar para o fundo
canvas-align-to-stage = Alinhar ao palco
canvas-align-to-group = Alinhar ao grupo
canvas-align-left = Alinhar à esquerda
canvas-align-center-x = Centralizar na horizontal
canvas-align-right = Alinhar à direita
canvas-align-top = Alinhar no topo
canvas-align-center-y = Centralizar na vertical
canvas-align-bottom = Alinhar embaixo
canvas-align-fill = Cobrir
canvas-align-fit = Conter
canvas-align-turned = Um item girado se alinha pela caixa de antes do giro.
canvas-group = Agrupar
canvas-ungroup = Desagrupar
canvas-delete = Excluir
canvas-image-asset = Imagem
canvas-image-fit = Ajuste
canvas-image-fit-contain = Conter
canvas-image-fit-cover = Cobrir
canvas-image-fit-stretch = Esticar
canvas-image-pixelated = Pixelado
    .description = Mantém nítidas as bordas dos pixels quando a imagem é desenhada em outro tamanho, para pixel art. Desligado, ela é suavizada.
canvas-image-slice = Nove partes
    .description = Margens nos pixels da própria imagem. Os cantos mantêm o tamanho, as bordas se esticam ao longo do seu lado e o centro nos dois sentidos. Uma imagem dividida preenche a sua caixa.
canvas-image-slice-left = Esquerda
canvas-image-slice-top = Topo
canvas-image-slice-right = Direita
canvas-image-slice-bottom = Base
canvas-length-limits = Limites
    .description = Em unidades, o mínimo e o máximo que este lado pode ter. Vazio é sem limite.
canvas-length-min = Mínimo
canvas-length-max = Máximo
canvas-length-no-limit = Nenhum
canvas-key-undo = Desfazer
    .description = Desfazer a última mudança no canvas, na fila ou nas playlists em foco
canvas-key-redo = Refazer
    .description = Refazer a mudança que acabou de ser desfeita
canvas-key-delete = Excluir item do canvas
    .description = Remover o item selecionado com tudo o que ele contém
canvas-key-group = Agrupar item do canvas
    .description = Envolver o item selecionado em um grupo novo
canvas-key-ungroup = Desagrupar itens do canvas
    .description = Tirar os itens de um grupo e remover o grupo
canvas-key-nudge-left = Mover item para a esquerda
    .description = Mover o item selecionado uma unidade para a esquerda
canvas-key-nudge-right = Mover item para a direita
    .description = Mover o item selecionado uma unidade para a direita
canvas-key-nudge-up = Mover item para cima
    .description = Mover o item selecionado uma unidade para cima
canvas-key-nudge-down = Mover item para baixo
    .description = Mover o item selecionado uma unidade para baixo
canvas-key-nudge-left-far = Mover item bem para a esquerda
    .description = Mover o item selecionado dez unidades para a esquerda
canvas-key-nudge-right-far = Mover item bem para a direita
    .description = Mover o item selecionado dez unidades para a direita
canvas-key-nudge-up-far = Mover item bem para cima
    .description = Mover o item selecionado dez unidades para cima
canvas-key-nudge-down-far = Mover item bem para baixo
    .description = Mover o item selecionado dez unidades para baixo
canvas-key-step-out = Sair da seleção
    .description = Selecionar o grupo que contém o item, depois nada. Durante um arraste, cancelá-lo e devolver o item ao lugar
canvas-shader-off = Shader desligado
canvas-shader-empty = Nenhum shader escolhido
canvas-shader-flat-note = Este shader lê a tela, uma imagem ou o próprio quadro anterior, ou usa mais de uma passada, então fica plano.
canvas-item-position-x = Posição X
canvas-item-position-y = Posição Y
canvas-item-position-z = Posição Z
canvas-item-sway = Balanço
    .units = Quanto um sinal cheio o desloca, em unidades.
    .degrees = Quanto um sinal cheio o gira, em graus.
canvas-route-target = { $item } { $property }
canvas-route-sway-quiet = Onde ele fica no silêncio, como fração do balanço do item neste eixo, contado a partir do valor da própria barra
canvas-route-sway-loud = Até onde ele vai com o sinal cheio; 100% é o balanço inteiro, abaixo de Quieto balança para o outro lado
canvas-route-stacked = Aqui toda rota conta. Deslocamentos se somam e frações de um ajuste se multiplicam.
canvas-place-aspect = Manter forma
    .description = Mantém a caixa nesta proporção de largura por altura, com o tamanho definido pela largura e pela altura acima e posicionada pela âncora
canvas-place-sizing = Tamanho da forma
    .description = Conter mantém a caixa inteira dentro da largura e da altura acima. Cobrir as preenche por completo, e o que passa do grupo ou do palco em volta é cortado.
canvas-place-sizing-fit = Conter
canvas-place-sizing-fill = Cobrir
canvas-place-aspect-picture = Da imagem
canvas-place-link = Vincular largura e altura
    .description = Ao digitar um lado, o outro muda para manter a forma da caixa, e arrastar uma alça também a mantém. Shift inverte isso durante um arrasto. Alt redimensiona a partir do centro.
canvas-section-arrange = Organizar
canvas-section-position = Posição
canvas-section-size = Tamanho
canvas-section-rotation = Rotação
canvas-section-look = Aparência
canvas-section-visibility = Visibilidade
canvas-section-pointer = Ponteiro
canvas-section-state = Estado
canvas-length-both = Ambos
canvas-stack = Empilhar itens
    .description = Coloca os itens do grupo um após o outro, cada um no próprio tamanho. O X e o Y deles os deslocam a partir daí.
canvas-stack-axis = Direção
canvas-stack-axis-y = Para baixo
canvas-stack-axis-x = Na largura
canvas-stack-gap = Espaçamento
canvas-stack-justify = Posicionamento
    .description = Onde a fileira de itens fica ao longo da direção
canvas-stack-align = Alinhamento
    .description = Onde cada item fica atravessado à direção
canvas-stack-start = Início
canvas-stack-center = Centro
canvas-stack-end = Fim
canvas-stack-overflow = Os itens passam { $units } unidades do grupo. Nada encolhe para caber.
canvas-stack-offset-note = Numa pilha, X e Y deslocam este item de onde a pilha o coloca. A âncora não o posiciona.
canvas-stack-align-off = { $tool } está desligado: a pilha do grupo posiciona este item nesse eixo
canvas-stack-padding = Preenchimento
    .description = Unidades que os itens mantêm das bordas do grupo: esquerda, topo, direita, base
canvas-stack-between = Distribuídos
canvas-stack-reverse = A partir do fim
    .description = Coloca os itens a partir da outra ponta, com o primeiro lá
canvas-stack-grow = Crescer
    .description = A parte deste item no espaço que sobra à pilha ao longo da direção dela, 0 para nenhuma. Ele cresce a partir do próprio tamanho, e os limites e a forma dele continuam valendo.
canvas-stack-margin = Margem
    .description = Unidades antes e depois deste item ao longo da pilha, somadas ao espaçamento
canvas-stack-align-self = Alinhamento
    .description = Onde este item fica atravessado à pilha
canvas-stack-align-self-stack = Como a pilha
canvas-stack-grow-held = Crescer define este lado: a pilha dá ao item a parte dele do espaço que sobra
canvas-stack-hug = Ajustar aos itens
    .description = Os lados que tiram o tamanho dos itens: ao longo da direção, a fileira de itens com seus espaçamentos e margens, e na transversal, o item mais largo. O preenchimento é somado a cada um.
canvas-stack-hug-none = Não
canvas-stack-hug-along = Ao longo
canvas-stack-hug-across = Na transversal
canvas-stack-hug-held = Ajusta-se aos itens: o tamanho do grupo neste lado acompanha o que ele contém
canvas-stack-hug-fraction = O grupo se ajusta aos itens neste lado, então uma fração dele conta como zero aqui
canvas-item-on-click = Ao clicar
    .description = Roda quando o item é clicado fora do modo de design.
canvas-item-on-click-none = Nada
canvas-text = Texto
canvas-text-font = Fonte
canvas-text-size = Tamanho
canvas-text-color = Cor
canvas-objects-empty = Nenhum objeto instalado
canvas-export-object = Exportar objeto
canvas-object-export-title = Exportar "{ $name }" como objeto
canvas-object-export-hint = O cartão é salvo no arquivo, então quem receber o objeto também o vê
canvas-object-name = Nome
canvas-object-name-placeholder = Como se chama
canvas-object-description-placeholder = O que é
canvas-object-exported = { $name } exportado
canvas-object-export-failed = Não foi possível exportar { $name }
canvas-object-place-body = Ele entra no meio do palco. Desfazer o tira de novo.
canvas-object-remove-body = Isto exclui o objeto instalado e deixa como está cada canvas onde ele foi colocado.
canvas-object-heavy = Ocupa { $size } MB ao ser extraído, mais que a maioria dos objetos
canvas-object-shaders-body = Aprovar deixa eles rodarem nesta máquina. Colocado sem aprovação, cada shader fica desligado e pede aprovação onde está.
canvas-object-place = Colocar
canvas-object-approve-place = Aprovar e colocar
canvas-object-place-failed = Não foi possível colocar { $name }
canvas-object-add-failed = Não foi possível adicionar { $file }
canvas-object-needs-canvas = { $name } adicionado. Objetos vão num canvas, e este layout ainda não tem nenhum.
canvas-weight-empty = Ainda não há nada nesta tela. Adicione um item com o + acima.
canvas-weight-items = { $count ->
    [one] Desenha { $count } item
   *[other] Desenha { $count } itens
}
canvas-weight-tally = { $items }: { $parts }
canvas-weight-joiner = { ", " }
canvas-weight-grids = { $count ->
    [one] { $count } grade de painéis
   *[other] { $count } grades de painéis
}
canvas-weight-grids-moving = { $count ->
    [one] { $count } grade de painéis, em movimento
   *[other] { $count } grades de painéis, { $moving } em movimento
}
canvas-weight-shaders = { $count ->
    [one] { $count } item de shader
   *[other] { $count } itens de shader
}
canvas-weight-surfaces = { $count ->
    [one] { $count } shader de painel
   *[other] { $count } shaders de painel
}
canvas-weight-depth = { $count ->
    [one] aninhado em { $count } nível
   *[other] aninhado em { $count } níveis
}
canvas-weight-many-grids = Itens de grade: { $count }, mais do que se desenha com fluidez
canvas-weight-many-shaders = Shaders de painéis e da janela: { $count }, mais do que se desenha com fluidez
canvas-case-show = Mostrar
canvas-case-same-image = Mesma imagem
canvas-case-same-color = Mesma cor
canvas-case-preview = Ver este caso no canvas
canvas-target-renderer = Renderizador
canvas-target-renderer-none = Nenhum escolhido
canvas-target-not-installed = { $id }, não instalado
canvas-target-renderer-off = { $label }, desligado
canvas-target-renderer-broken = { $label }, não pode rodar
canvas-target-resolution = Resolução
canvas-target-pixels-wide = Largura em pixels
canvas-target-pixels-high = Altura em pixels
canvas-target-size = Tamanho
    .description = Seguindo o item, desenha no tamanho do item na tela vezes a escala de renderização, e um renderizador que muda de tamanho acompanha sem reiniciar. Fixo desenha nos pixels abaixo
canvas-target-size-follow = Seguir o item
canvas-target-scale = Escala de renderização
    .description = Os pixels como parte do tamanho na tela. Mais alta é mais nítida e custa mais
canvas-target-fit = Ajuste
    .description = Quando a forma da imagem não é a da caixa: Conter mostra tudo com faixas, Cobrir preenche a caixa e corta, Esticar preenche e deforma
canvas-target-settings = Configurações do renderizador
    .description = O que este renderizador deixa configurar, nas palavras dele
canvas-target-rests = Pausar com a música
    .description = Enquanto a música está pausada ou parada, o último quadro fica na tela e nada roda até ela voltar a tocar
canvas-target-panel-frame-rate = Mostrar taxa de quadros
    .description = Quadros por segundo no canto do painel, ao lado da taxa com que o renderizador envia e dos quadros que o rox descartou como rasgados ou recusados
canvas-target-frame-rate-detail = enviados { $sent } fps, { $torn } rasgados, { $refused } recusados
canvas-target-prompt = Explicar quando vazio
    .description = Fora do modo de design, sem imagem, ele diz o motivo no próprio quadro e oferece a solução, como escolher um renderizador. Desligado deixa em branco
canvas-target-status = Estado
canvas-target-starting = Iniciando
canvas-target-retrying = Não conseguiu iniciar, vai tentar de novo: { $error }
canvas-target-running = Rodando
canvas-target-paused = Pausado enquanto está oculto ou fora do palco
canvas-target-resting = Pausado enquanto a música está pausada ou parada
canvas-target-stopped = Parado
canvas-target-refused-missing = Parado: nenhum renderizador com este id está instalado
canvas-target-refused-broken = Parado: o renderizador não carrega. A página Renderizadores diz por quê
canvas-target-refused-not-renderer = Parado: o pacote com este id não é um renderizador
canvas-target-refused-not-approved = Parado: ele é novo ou mudou no disco, e precisa ser ligado de novo
canvas-target-refused-never = Parado: ele nunca foi ligado
canvas-target-refused-tier = Parado: este sistema agora o isola de outro jeito do que quando foi ligado, e ele precisa ser ligado de novo
canvas-target-refused-off = Parado: ele está desligado
canvas-target-refused-stopped = Parado depois de fechar cinco vezes em dez minutos
canvas-target-refused-size = Parado: um renderizador desenha de { $min_width } por { $min_height } até { $max_width } por { $max_height } pixels
canvas-target-refused-start = Parado: ele não conseguiu iniciar. { $error }
canvas-target-share-choice = { $name } (do { $system })
canvas-target-share-absent = { $name }, não está enviando agora
canvas-target-share-asks = "{ $name }" vem de outro programa pelo { $system }. Mostrá-lo abre a imagem desse programa dentro do rox
canvas-target-share-agree = Mostrar
canvas-target-share-waiting = Aguardando "{ $name }": nenhum programa está enviando agora
canvas-target-share-own = O próprio rox envia "{ $name }", então não aparece aqui
canvas-target-share-other-card = Parado: "{ $name }" é desenhado em outra placa de vídeo, e o rox só o abre na placa em que o rox desenha
canvas-target-share-too-large = Parado: "{ $name }" tem { $width } por { $height } pixels, acima do limite de { $max } por lado
canvas-target-share-device-lost = Parado: o dispositivo gráfico que lê "{ $name }" parou de responder
canvas-target-share-failed = Parado: não dá para ler "{ $name }". { $error }
canvas-target-start-again = Iniciar de novo
canvas-target-switch-on = Ligar...
canvas-target-open-settings = Abrir configurações de renderizadores
canvas-target-signals = Sinais
canvas-target-signals-missing = Ainda não estão no conjunto: { $signals }
canvas-target-signals-add = Adicionar sinais
canvas-target-signal-named = { $name } ({ $signal })
canvas-target-signals-title = Adicionar os sinais que { $name } segue?
canvas-target-signals-body = O conjunto ainda não os tem. Depois de adicionados, a janela Sinais pode alterá-los ou apagá-los.
canvas-target-signals-not-now = Agora não
canvas-target-signals-confirm = Adicionar
canvas-target-panel-empty = Nenhum renderizador escolhido
canvas-target-panel-pick = Escolher um renderizador
canvas-target-panel-none = Nenhum renderizador instalado
canvas-target-panel-renderer = Renderizador
    .description = O programa que desenha neste painel
canvas-target-panel-sizing = Tamanho
    .description = Uma resolução fixa, ou o tamanho do painel vezes a escala de renderização. Um renderizador que muda de tamanho acompanha o painel sem reiniciar
canvas-target-panel-fixed = Fixo
canvas-target-panel-match = Seguir o painel
canvas-target-panel-size = Largura e altura em pixels
canvas-weight-targets = Alvos de renderização { $count }, { $megapixels } megapixels
canvas-weight-heavy-targets = Alvos de renderização: { $megapixels } megapixels, mais do que se desenha com fluidez
canvas-weight-heavy-targets-following = Alvos de renderização: { $megapixels } megapixels, mais do que se desenha com fluidez. Seguem o seu item e só contam quando desenham: { $count }

## Add-ons

addons-window-title = Complementos
menu-addons = Complementos
keymap-open-addons = Complementos
    .description = Explore espaços de trabalho, renderizadores e plugins para instalar
keymap-browse-workspaces = Explorar espaços de trabalho
    .description = Veja todos os espaços de trabalho com a prévia e aplique, exporte ou exclua um
addons-placeholder = Buscar por nome, autor, resumo ou tag
addons-tab-all = Todos
addons-tab-workspaces = Espaços de trabalho
addons-tab-plugins = Plugins
addons-tab-updates = Atualizações
addons-kind-workspace = Espaço de trabalho
addons-kind-plugin = Plugin
addons-kind-object = Objeto
addons-loading = Carregando os complementos
addons-unreachable = Não foi possível alcançar os complementos
addons-saved-copy = Não foi possível alcançar os complementos. Esta é a última lista salva.
addons-local-only = Não foi possível alcançar os complementos. A lista mostra só o que está neste computador.
addons-retry = Tentar de novo
addons-empty = Nada aqui ainda
addons-none = Nada nos complementos corresponde a "{ $text }"
addons-more = Mostrando os primeiros { $shown }. Busque para filtrar.
addons-pick = Escolha um pacote para vê-lo aqui
addons-by = por { $author }
addons-installed = Instalado
addons-install = Instalar
addons-update = Atualizar
addons-update-available = Atualização disponível
addons-cancel = Cancelar
addons-downloading = { $done } de { $total }
addons-busy = { $name } ainda está sendo instalado
addons-install-failed = Não foi possível instalar: { $reason }
addons-installed-quiet = Instalado. Abra uma janela do rox para usá-lo.
addons-record-loading = Carregando os detalhes
addons-record-failed = Não foi possível carregar os detalhes: { $reason }
addons-version = Versão
addons-published = Publicado
addons-license = Licença
addons-size = Tamanho
addons-size-from = { $size } de { $host }
addons-downloads = Downloads
addons-stars = Estrelas
addons-platforms = Plataformas
addons-runs-on = Funciona em { $platforms }
addons-tags = Tags
addons-needs = Precisa de
addons-homepage = Site
addons-notes = Nesta versão
addons-link-unknown = Os complementos não têm nenhum pacote chamado { $id }
addons-link-too-new = { $name } precisa de um rox mais novo que este
addons-why-no-connection = sem conexão com o servidor
addons-why-timed-out = o servidor demorou demais para responder
addons-why-refused = o servidor recusou a solicitação ({ $status })
addons-why-redirected = o servidor enviou um redirecionamento, e o rox não segue nenhum aqui
addons-why-too-large = a resposta do servidor de complementos é maior do que o rox aceita
addons-why-wrong-size = o download não tem o tamanho que os complementos informam
addons-why-wrong-checksum = o download não confere com o checksum que os complementos informam
addons-why-cancelled = a instalação foi cancelada
addons-why-unreadable = não foi possível ler a resposta do servidor de complementos ({ $detail })
addons-why-no-index = os complementos ainda não carregaram
addons-why-no-package = os complementos não têm nenhum pacote chamado { $id }
addons-why-too-new = precisa do rox v{ $version } ou mais novo
addons-why-busy = outra instalação ainda está em andamento
addons-why-not-package = o download não é um pacote que o rox consiga ler ({ $detail })
addons-why-interrupted = a instalação parou antes de terminar
addons-updates-chip = { $count ->
    [one] { $count } atualização de complementos
   *[other] { $count } atualizações de complementos
}
addons-updates-chip-tip = Versões mais novas do que foi instalado pelos complementos

canvas-look-hover = Ao passar o ponteiro
canvas-look-pressed = Ao pressionar
canvas-look-preview = Ver este visual no canvas
canvas-weight-animates = Rotas de tempo: { $count }. O canvas continua redesenhando enquanto aparece, mesmo com a música parada.
route-time = Tempo
route-time-note = Segue o relógio do próprio canvas, não a música, e mantém o canvas desenhando enquanto aparece
route-time-period = Período
    .description = Segundos de um ciclo completo
route-time-shape = Forma
route-time-shape-sine = Seno
route-time-shape-triangle = Triângulo
route-time-shape-saw = Dente de serra
route-time-phase = Fase
    .description = Onde começa no ciclo, para que itens com o mesmo período não se movam juntos
route-time-low = Baixo
    .description = Aonde o ponto mais baixo da onda o leva
route-time-high = Alto
    .description = Aonde o ponto mais alto da onda o leva
route-curve = Curva
    .description = Como a leitura se curva entre as duas pontas
route-curve-linear = Linear
route-curve-ease-in = Entrada suave
route-curve-ease-out = Saída suave
route-curve-ease-in-out = Entrada e saída suaves
route-curve-power = Expoente
unit-seconds = { $value } s

## Canvas multi-selection

canvas-key-select-all = Selecionar todos os itens da tela
    .description = Seleciona todos os itens ao lado do selecionado, ou todos os do palco
canvas-set-count = { $count ->
    [one] Um item selecionado
   *[other] { $count } itens selecionados
}
canvas-set-mixed = Misto
canvas-set-visible = Visível
canvas-align-to-selection = Alinhar à seleção
canvas-align-tip-stage = { $tool }, em relação ao palco
canvas-align-tip-group = { $tool }, em relação ao grupo
canvas-align-tip-selection = { $tool }, em relação aos limites da seleção
canvas-distribute-x = Distribuir na horizontal, com espaços iguais
canvas-distribute-y = Distribuir na vertical, com espaços iguais

## Reduce Motion

settings-appearance-high-contrast = Alto contraste
    .description = Controles contorna botões, interruptores e controles deslizantes. Cores destaca mais do fundo o texto, as bordas e o destaque do tema
settings-appearance-high-contrast-off = Desligado
settings-appearance-high-contrast-controls = Controles
settings-appearance-high-contrast-colors = Cores
settings-appearance-high-contrast-both = Ambos
settings-appearance-reduce-motion = Reduzir o movimento
    .description = Parar o movimento decorativo: os itens do canvas que flutuam numa rota de tempo ficam onde começam, e os visuais ao passar o ponteiro trocam sem transição. Seguir o sistema usa a preferência de movimento reduzido da área de trabalho
    .keywords = animacao movimento acessibilidade parado
settings-appearance-reduce-motion-plain = Reduzir o movimento
    .description = Parar o movimento decorativo: os itens do canvas que flutuam numa rota de tempo ficam onde começam, e os visuais ao passar o ponteiro trocam sem transição
    .keywords = animacao movimento acessibilidade parado
settings-appearance-reduce-motion-system = Seguir o sistema
settings-appearance-reduce-motion-on = Ligado
settings-appearance-reduce-motion-off = Desligado
canvas-weight-held-still = Rotas de tempo: { $count }, paradas por Reduzir o movimento, então este canvas só desenha quando outra coisa muda
canvas-case-look-hover = Ao passar o ponteiro neste caso
canvas-case-look-pressed = Ao pressionar neste caso
canvas-state-heading-player = Player
canvas-state-heading-track = Faixa atual
canvas-state-heading-canvas = Canvas
canvas-state-heading-app = App
canvas-state-track-title = Título da faixa
canvas-state-track-artist = Artista da faixa
canvas-state-track-albumartist = Artista do álbum
canvas-state-track-album = Álbum da faixa
canvas-state-track-track = Número da faixa
canvas-state-track-year = Ano da faixa
canvas-state-track-genre = Gênero da faixa
canvas-state-track-station = Nome da estação
canvas-state-track-source = Origem da faixa
canvas-state-track-format = Formato da faixa
canvas-case-field-empty = Vazio
canvas-case-field-present = Preenchido
canvas-state-art = Capa
canvas-case-art-present = Tem capa
canvas-case-art-none = Sem capa
canvas-state-shape = Formato do canvas
canvas-case-shape-wide = Largo
canvas-case-shape-tall = Alto
canvas-case-place = Posição
canvas-case-stack = Empilhamento
canvas-case-own = Própria neste caso
canvas-case-items = A do item
canvas-case-reset = Redefinir
canvas-case-place-hint = Veja este caso e depois mova ou redimensione o item para dar a ele uma posição própria aqui.
canvas-state-add = Adicionar estado
    .description = Segue mais um estado ao mesmo tempo. Um caso pode então indicar um valor para cada um.
canvas-state-also = Também segue
canvas-case-any = Qualquer um
canvas-case-add = Adicionar caso
canvas-case-remove = Remover este caso
canvas-case-number = Caso { $n }
canvas-case-rule = Dos casos que se encaixam, aparece o que indica mais valores. Em caso de empate, vale o primeiro.
canvas-ease-by-state = Padrão conforme o que muda
canvas-item-hit = Recebe o ponteiro
    .description = Onde um clique neste item cai fora do modo de design. Deixar passar entrega o ponteiro ao que está atrás.
canvas-hit-box = Caixa inteira
canvas-hit-off = Deixar passar
canvas-hit-picture = A imagem
canvas-ease = Troca de caso
    .description = Quanto o item leva para passar a um novo caso fora do modo de design.
canvas-ease-default = Padrão ({ $ms } ms)
canvas-ease-cut = Corte
canvas-ease-ms = { $ms } ms
canvas-visibility-show = Mostrar
    .description = Fora do modo de design, o item pode ficar oculto até que o ponteiro o faça aparecer.
canvas-visibility-always = Sempre
canvas-visibility-hovered = Ao passar o ponteiro
canvas-visibility-moving = Enquanto o ponteiro se move
canvas-visibility-area = Área do ponteiro
canvas-visibility-area-item = O item
canvas-visibility-area-canvas = Todo o canvas
canvas-visibility-hidden = Quando oculto
    .description = A opacidade dele até lá. Em 0%, ele não é desenhado e os cliques vão para o que estiver atrás.
canvas-visibility-fade-in = Surgimento
canvas-visibility-fade-out = Desaparecimento
canvas-visibility-hide-after = Ocultar após
canvas-visibility-hide-after-hovered = Quanto tempo ele fica depois que o ponteiro sai.
canvas-visibility-hide-after-moving = Quanto tempo ele fica depois que o ponteiro para.
canvas-visibility-effect = Efeito
canvas-visibility-effect-fade = Esmaecer
canvas-visibility-effect-slide = Esmaecer e deslizar
canvas-visibility-preview = Reproduz a transição no canvas. Depois aponte para o item para trazê-lo de volta

## Add-ons: renderers, what a look needs, and the Add-ons address

addons-tab-renderers = Renderizadores
addons-kind-renderer = Renderizador
addons-install-failed-from = Não foi possível instalar de { $host }: { $reason }
addons-installed-from-file = Instalado a partir de um arquivo
addons-why-not-a-package = o download não é um pacote que o rox consiga ler
addons-tier-sandboxed = Numa sandbox
addons-tier-network = Numa sandbox, usa a rede
addons-tier-folders = Numa sandbox, lê as suas pastas
addons-tier-network-folders = Numa sandbox, usa a rede e as suas pastas
addons-tier-unconfined = Roda com as suas permissões
addons-tier-unknown = Não diz se está numa sandbox
addons-tier-here = Aqui roda com as suas permissões
addons-runs-unknown = A ficha dele não diz se ele roda numa sandbox. Ele pode rodar com as suas permissões.
addons-hosts = Conecta-se a { $hosts }
addons-hosts-more = { $hosts } e mais { $more }
addons-no-sandbox-here = O rox não tem sandbox neste sistema. Estes rodam com as suas permissões.
addons-source = Origem
addons-sandboxed-only = Só em sandbox
addons-compatible = Funciona neste computador
addons-sort = Ordenar
addons-sort-name = Nome
addons-filters = Filtros
addons-hide-local = Ocultar o que só está neste computador
addons-view-filtered = { $sort }, filtrado
addons-filtered = Nada aqui passa pelos filtros
addons-hidden = { $count ->
    [one] Os filtros ocultam um
   *[other] Os filtros ocultam { $count }
}
addons-rows-tip = Linhas espaçosas ou compactas
addons-website-tip = Abrir o site de complementos, com os passos para adicionar os seus
addons-no-build-why = Sem versão para { $platform }. Funciona em { $platforms }.
addons-no-build-none = Sem versão para { $platform }.
addons-unstable = Instável em { $platform }: { $note }
addons-update-wider-mark = Pede mais
addons-update-wider = Esta atualização pede mais que a versão que você tem:
addons-wider-hosts = Mais hosts que a versão que você tem
addons-update-changed = Esta atualização muda como ele roda. Não pede nada novo. A versão que você tem: { $was }
addons-update-uncompared = O rox não consegue saber se esta atualização pede mais do que a versão que você tem.
addons-no-listings = Não há listas de complementos nas configurações. A lista mostra só o que está neste computador.
addons-unreached-saved = Não foi possível alcançar { $host }. Os pacotes dele vêm da última lista salva.
addons-unreached-missing = Não foi possível alcançar { $host }. Os pacotes dele não aparecem.
addons-unreached-why = { $host }: { $reason }
addons-refresh-tip = Atualizar as listas
addons-refresh-running = Atualizando as listas
addons-refresh-fetched = { $count ->
    [one] { $host }: um pacote
   *[other] { $host }: { $count } pacotes
}
need-missing = { $kind ->
    [renderer] O renderizador { $name } não está instalado
   *[plugin] O plugin { $name } não está instalado
}
need-unlisted = { $kind ->
    [renderer] O renderizador { $name } não está instalado, e os complementos não o listam
   *[plugin] O plugin { $name } não está instalado, e os complementos não o listam
}
need-unknown = { $kind ->
    [renderer] O renderizador { $name } não está instalado
   *[plugin] O plugin { $name } não está instalado
}
need-off = { $name } ({ $kind }) está desligado
need-not-running = { $name } ({ $kind }) não está em execução
need-broken = { $name } ({ $kind }) não carrega
need-no-program = { $name } ({ $kind }) precisa de um programa que não foi encontrado
need-ready = { $name } ({ $kind })
need-ready-bare = { $id }
need-find = Procurar nos complementos
need-open-plugins = Abrir configurações de plugins
canvas-target-needs = Parado: { $need }
canvas-target-last-words = { $reason }. A última coisa que escreveu: { $words }
canvas-target-refused-no-program = { $count ->
    [one] Parado: ele precisa de { $programs }, que não foi encontrado. Adicione a pasta que o contém em Pastas de programas
   *[other] Parado: ele precisa de { $programs }, que não foram encontrados. Adicione as pastas que os contêm em Pastas de programas
}
settings-plugins-standing-quit = Parado: fechou cinco vezes em dez minutos
settings-plugins-standing-restarting = Fechou, iniciando de novo
settings-plugins-renderer-last-words = A última coisa que escreveu
settings-plugins-card-ask-programs = Os programas que ele executa, fora das pastas do sistema
settings-plugins-card-programs-moved = Um programa que ele executa está em outro caminho do que quando você o ligou pela última vez.
settings-application-section-addons = Complementos
settings-application-addons-listings = Listas de complementos
    .description = De onde a janela de complementos e a verificação de atualizações leem. A janela mostra todas juntas. O que você instalou de uma lista só recebe atualizações dela
settings-application-addons-own = a do próprio rox
settings-application-addons-none = Nenhuma lista. Os complementos mostram só o que está neste computador.
settings-application-addons-address-refused = Um endereço https só com um host, como https://addons.example.org
track-info-scrobbles-need-account = As contagens de scrobbles aparecem quando uma conta do Last.fm é conectada em Configurações > { $page }
track-info-scrobbles-need-lookups = As contagens de scrobbles precisam do Last.fm ativado em Configurações > { $page }
lastfm-pro-required-own = O Last.fm está recusando sua chave de API: a conta dona de uma chave precisa de uma assinatura Last.fm Pro. O scrobbling continua funcionando. Faixas amadas, a importação do histórico de reprodução, informações de artistas e contagens de scrobbles ficam vazias até essa conta ter o Pro
lastfm-pro-required-builtin = O Last.fm está recusando a chave de API que vem com esta versão do rox, porque o dono dela não tem uma assinatura Last.fm Pro ativa. O scrobbling continua funcionando. Faixas amadas, a importação do histórico de reprodução, informações de artistas e contagens de scrobbles ficam vazias até isso ser resolvido do lado do rox
settings-library-link-recordings = Vincular gravações iguais
    .description = Uma faixa em vários lançamentos conta como uma só música quando seus arquivos compartilham o ID de gravação do MusicBrainz ou o ISRC, com uma avaliação, um coração e um contador de reproduções. Vincular à mão funciona de qualquer forma
panel-link-recordings = Vincular como a mesma gravação
panel-unlink-recording = Desvincular gravação
panel-set-original = Definir como gravação original
panel-auto-original = Escolher a original automaticamente
duplicates-link = Vincular
duplicates-link-tooltip = Tratar estas cópias como uma só gravação: elas compartilham avaliação, coração e contador de reproduções, e saem desta lista
duplicates-leave-out = Não é duplicata: deixar esta cópia fora da lista e sem vínculo
duplicates-left-out = Excluídas ({ $count })
duplicates-left-out-tooltip = Faixas que você marcou como não duplicadas
duplicates-left-out-hint = Marcadas como não duplicadas, ao lado das cópias correspondentes. Devolva uma para que ela seja comparada e vinculada de novo.
duplicates-put-back = Devolver
tasks-job-recordings = Busca de gravações
tasks-start-identify = Identificar
tasks-identifying = Identificando { $progress }
tasks-recordings-none = Nada a identificar: toda faixa que divide o título com uma de outro álbum tem um ID de gravação ou já foi verificada
tasks-recordings-pending = Arquivos com possíveis duplicatas a identificar: { $count }
tasks-recordings-pending-estimate = Arquivos com possíveis duplicatas a identificar: { $count }, { $estimate }
tasks-recordings-found = Identificados na última passagem: { $count }
tasks-recordings-linking-off = Ative primeiro “Vincular gravações iguais” nas configurações da biblioteca
tasks-recordings-no-key = Precisa do AcoustID: ative-o e adicione uma chave de aplicativo na página Provedores
pass-recordings-title = Arquivos a identificar: { $count }
pass-recordings-body = Calcula a impressão digital de cada arquivo e pergunta ao AcoustID qual gravação é, uma requisição por arquivo. Só são consultados arquivos que dividem título e artista com uma faixa de outro álbum, e um arquivo sem correspondência não é consultado de novo. Nada é gravado nos seus arquivos
pass-identify = Identificar
tasks-job-lyrics = Letras que faltam
tasks-start-download-missing = Baixar o que falta
tasks-lyrics-running = Baixando letras { $progress }
tasks-lyrics-none = Não resta nada para buscar
tasks-lyrics-partial = Faixas sem letra para buscar: { $missing } de { $total }
tasks-lyrics-takes = , buscá-las leva { $estimate }
tasks-lyrics-no-match = Buscadas sem um resultado seguro: { $count }. São buscadas de novo depois de { $days } dias
tasks-lyrics-found = Letras salvas na última passagem: { $count }
tasks-lyrics-no-provider = Nenhum provedor de letras está ligado. Ligue antes o LRCLIB em Configurações > { settings-page-providers }
tasks-lyrics-provider-down = o provedor de letras não responde ({ $error }). A próxima passagem continua daqui
tasks-lyrics-save-failed = não foi possível salvar as letras ({ $error })
pass-lyrics-title = { $count ->
    [one] Buscar a letra de 1 faixa?
   *[other] Buscar a letra de { $count } faixas?
}
pass-lyrics-body = Cada faixa sem letra é buscada online pelo artista, título, álbum e duração, cerca de uma por segundo, e a música continua tocando. Só é salvo um resultado de que o rox tem certeza, e a letra que uma faixa já tem nunca é substituída. Uma faixa sem resultado seguro é buscada de novo no mínimo depois de { $days } dias. Você pode parar a qualquer momento, e a próxima passagem continua dali. { $lands }
pass-lyrics-lands-store = As letras vão para a pasta de dados do rox e seus arquivos ficam em paz.
pass-lyrics-lands-sidecar = As letras vão para um arquivo ao lado de cada faixa.
pass-lyrics-lands-tag = As letras são escritas nas tags dos seus arquivos de música.
pass-download = Baixar
metadata-field-linked = Gravações vinculadas
metadata-linked-original = { $album } (original)
settings-providers-acoustid-key-kind = Usa uma chave de aplicativo, registrada em acoustid.org/new-application. A chave de API de usuário na página da sua conta AcoustID é outra chave e é recusada
tasks-recordings-key-refused = O AcoustID recusou a chave. É preciso uma chave de aplicativo de acoustid.org/new-application, não a chave de API de usuário da página da sua conta
settings-key-checking = Verificando a chave
settings-key-accepted = Chave aceita
settings-key-failed = Não foi possível verificar a chave: { $error }
settings-integrations-lastfm-bad-key = O Last.fm não conhece essa chave de API, ou a suspendeu
settings-integrations-lastfm-bad-secret = O Last.fm conhece a chave de API, mas o segredo compartilhado não corresponde a ela
settings-integrations-subsonic-status-checking = Verificando o servidor...

picker-text = Texto
picker-background = Fundo
picker-border = Borda
picker-line = Linha
picker-shape = Forma
picker-picture = Imagem
picker-shader = Shader
picker-window = Janela
picker-app-role = { $role } (cor do app)
picker-no-role = Nenhuma configuração de cor
picker-row = { $part }: { $roles }
picker-row-elsewhere = { $part }: { $roles } ({ $panel })
