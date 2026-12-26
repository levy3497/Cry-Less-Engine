# Dissecação e plano de otimização

Proposta, sobre `next` em `206379a`. Saiu da leitura do código: **nada aqui foi medido nem reproduzido**. "Pico" é um quadro muito mais caro que os vizinhos. O que [o plano da placa](plano-gpu.md) já fez e mediu continua valendo.

## Diagnóstico

O problema é da engine inteira, do duplo clique ao último quadro. Quatro causas se repetem em quase todas as partes:

1. **Sem teto.** Lâmpadas, sondas, texturas, sons, raios e threads crescem com o conteúdo, sem limite nem aviso.
2. **Tudo na mesma fila.** Carregar, subir à placa, assar luz, refazer caminhos e gravar esperam na thread do jogo.
3. **Tudo de novo.** Cena, listas, cópias e buffers são refeitos mesmo sem mudança.
4. **Falha calada.** O que dá errado fecha o jogo sem dizer o quê.

## 1. O jogo morre sem dizer nada

| # | Achado | Onde |
| --- | --- | --- |
| F1 | **O jogo pronto não tem console.** Erro e pânico vão para uma saída que o jogador não vê: a janela fecha, ou nem abre. Não há registro em arquivo | `crates/tool/template/main.rs`, `lib.rs`, `run` |
| F2 | A placa é pedida com os limites padrão do `wgpu`, sem plano B com menos. Só há Vulkan e DX12 | `render/mod.rs`, `Renderer::new`; `Cargo.toml` |
| F3 | Falta de memória de vídeo ou recurso inválido derrubam o jogo: não há tratamento de erro da placa, só de placa perdida | `window.rs` |
| F4 | Textura de GLB não tem o tamanho conferido. Uma maior do que a placa aceita derruba o jogo (PNG solto é conferido) | `model.rs`, `load`; `render/mod.rs`, `upload` |
| F5 | Arquivo ausente ou estragado em `resources/` é pânico | `files.rs`, `finish_loading` |
| F6 | A placa é pedida sem preferir a de alto desempenho | `window.rs` |

## 2. Começar o jogo

| # | Achado | Onde |
| --- | --- | --- |
| I1 | **`setup` roda antes de a janela existir.** Todo carregamento pedido ali acontece sem nada na tela, e não há como mostrar tela de carga | `lib.rs`, `setup`; `window.rs` |
| I2 | Uma thread por arquivo, sem limite; `finish_loading` para o jogo até a última | `files.rs` |
| I3 | Modelos e imagens só sobem à placa no primeiro aparecimento, e os níveis menores saem no processador, com potência por canal | `render/mod.rs`, `textures`; `textures.rs` |
| I4 | Shaders são montados e compilados na abertura ou no primeiro uso, sem cache entre execuções | `render/mod.rs` |

## 3. Memória

| # | Achado | Onde |
| --- | --- | --- |
| M1 | Texturas vão sem compressão, e a cópia decodificada de cada modelo e imagem fica também na memória principal | `model.rs`; `render/mod.rs`, `upload` |
| M2 | Sons e música são decodificados inteiros; não há leitura aos poucos. Minutos de música são dezenas de MB cada | `audio.rs`, `load` |
| M3 | As imagens de efeito só têm tamanho cheio quando o efeito que as usa está ligado; com `antialias` no máximo ainda são grandes | `render/post.rs` |
| M4 | Não há total de memória à vista nem descarte automático do que não se usa | |

## 4. Lógica do jogo: a própria interface custa

| # | Achado | Onde |
| --- | --- | --- |
| L1 | `get` e `each` devolvem cópias; `each` aloca e ordena a cada chamada. O uso normal é copiar, mudar e gravar | `lib.rs` |
| L2 | `find` percorre **todos** os objetos e copia componente por componente | `lib.rs`, `find` |
| L3 | `ray` e `sweep` testavam todos os colisores; agora os sólidos longe saem pela árvore da física. Andadores e corpos ainda são testados um a um | `physics.rs`, `ray` |
| L4 | Cada andador é movido em sequência e troca de tipo de corpo duas vezes por passo; `light_crowd`, que evita isso, vem desligado | `physics.rs`, `walk` |
| L5 | Com seguidores, quando um sólido ou terreno é escrito, todos são copiados e o piso é refeito no mesmo passo. Sem escrita, nada é lido; a física segue a mesma marca | `navigation.rs`, `step`, `solids` |

## 5. Gravação

| # | Achado | Onde |
| --- | --- | --- |
| G1 | Na janela, o passo escreve o arquivo e segue; a confirmação do disco e a troca de nome correm ao fundo. Uma falha aí aparece em `save_error` alguns passos depois | `save.rs`, `put` |
| G2 | Cada valor é escrito e lido de volta para conferir, o dobro do trabalho | `save.rs`, `Codec` |
| G3 | As opções são serializadas a cada passo para comparar. Arrastar um controle de volume grava no disco a cada passo | `save.rs`, `keep_options` |

## 6. Quadro

### Ritmo e compilação

| # | Achado | Onde |
| --- | --- | --- |
| R1 | **Não há interpolação entre passos.** A lógica anda a 60 Hz e a tela mostra o último passo: trepida mesmo com FPS alto | `window.rs` |
| R2 | Um quadro lento roda até 8 passos e fica mais lento | `window.rs`, `MAX_CATCH_UP` |
| R3 | Passo, preparo e desenho em fila por padrão (`multithread` desligado) | `window.rs` |
| D1 | **Em desenvolvimento, `wgpu`, `naga`, `egui`, `winit` e `kira` ficam sem otimização**, e `cle start` usa essa compilação se não se pede `release` | `crates/tool/src/project.rs` |
| D2 | Nessa compilação o `wgpu` liga a validação por padrão | `window.rs` |
| D3 | A versão do jogador sai com LTO leve e `codegen-units = 1`; a compilação do `pack` demora mais | `crates/tool/src/pack.rs` |

### Processador

| # | Achado | Onde |
| --- | --- | --- |
| C1 | A lista de desenho é montada inteira a cada quadro e comparada depois | `render/scene.rs` |
| C2 | Cada personagem animado em um tempo próprio ganha, a cada passo, um esqueleto, um grupo de ligação e um despacho; o buffer de placa agora vem de uma pose que saiu | `render/mod.rs`, `meshes` |
| C3 | Buffers e grupos novos a cada quadro (luzes, sombras, marcas, partículas, ossos, recorte) | `render/mod.rs`, `paint` |
| C4 | Cada passe percorre as instâncias e aloca listas | `render/mod.rs`, `objects` |
| C5 | Modelos só se juntam em um desenho na mesma pose: multidão animada é um desenho por parte, por personagem, em cada passe | `render/scene.rs` |
| C6 | Menus são triangulados a cada quadro | `ui.rs` |

### Placa

| # | Achado | Onde |
| --- | --- | --- |
| P1 | **Cada lâmpada com sombra desenha a cena 6 vezes**, sem recorte por face. Com 16 lâmpadas são 96 passes | `render/mod.rs`, `paint` |
| P2 | As 16 com sombra são as primeiras criadas, mesmo longe ou fora da tela | `render/shadow.rs` |
| P3 | Sombras são refeitas todo quadro, com tudo parado | idem |
| P4 | Sem passe de profundidade nem oclusão: o escondido é desenhado e iluminado | `render/mod.rs` |
| P5 | Um único shader para tudo; a lista de lâmpadas não considera profundidade | `render.wgsl`, `render/tiles.rs` |
| P6 | Feixes: 32 amostras por pixel, cada uma com até 2 leituras de sombra (na emenda das cascatas) | `render.wgsl`, `aired` |
| P7 | Até cerca de 16 passes de tela cheia nos efeitos | `render/post.rs` |
| P8 | Sem escala abaixo de 100%. Sem LOD a não ser que o jogo ligue `detail` | `render/mod.rs` |

### Picos

| # | Achado | Onde |
| --- | --- | --- |
| S1 | Com `Probes`, uma segunda cena é montada para saber se algo mudou; na janela, uma vez a cada 15 quadros | `render/probes.rs` |
| S2 | **Se mudou, as sondas são refeitas nesse mesmo quadro:** até 256, 6 faces, 3 voltas | idem |
| S3 | O céu com `atmosphere` é calculado no processador quando o sol anda | `render/air.rs` |
| S4 | Uma marca com imagem nova refaz o conjunto inteiro | `render/decals.rs` |

## 7. Trabalho de quem faz o jogo

| # | Achado | Onde |
| --- | --- | --- |
| T1 | `cle profile` mede o passo por etapa e um quadro só: não separa passes da placa, alocações nem picos, nem a memória ou a carga | `lib.rs`, `profile` |
| T2 | Compilar pela ferramenta não mostra andamento nem tem limite de tempo | `crates/tool/src/lib.rs`, `build` |
| T3 | `back` e `reload` repetem o jogo desde o começo: quanto mais longa a sessão, mais demora | `crates/tool/src/lib.rs`, `replay` |

## A nova forma

A interface dos jogos e a física ficam. Mudam quatro regras, para a engine toda:

1. **Nada falha calado.** Registro em arquivo, aviso na tela, e uma alternativa menor quando a placa não dá conta.
2. **Tudo tem orçamento.** Quadro, passo, memória, carga, lâmpadas, raios. Quando estoura, a engine reduz a qualidade ou avisa, e a medida mostra.
3. **Nada lento na thread do jogo.** Carga, subida, luz, caminhos e gravação vão em segundo plano ou em fatias, entrando em passos definidos para o jogo continuar igual.
4. **Só se refaz o que mudou.** Cena guardada na placa, sombras e listas reaproveitadas, consultas pelo que mudou e pelo que está perto.

Não é reescrever a engine: cada linha abaixo vira um ou mais PRs que deixam o jogo funcionando.

## O que o Bevy e os jogos antigos ensinam

Os jogos antigos decidiam o teto antes de escrever o código e faziam o conteúdo caber nele. O Bevy evita refazer e evita esperar. A CLE precisa das duas coisas.

### Regras de engenharia

| Regra | De onde | Na CLE | Achados |
| --- | --- | --- | --- |
| **Calcular antes, não jogando** | Crash calculava visibilidade e ordem fora do console; Quake guardava o que cada região vê (PVS); Doom ordenava o mapa na construção. O Bevy processa os recursos antes de publicar | `cle pack` entrega textura já comprimida com níveis menores, modelo já convertido, e luz e caminhos do que é parado já prontos | I1–I4, M1, S1–S3 |
| **Teto fixo, com queda suave** | Crash tinha um número de polígonos por vista. Os limites fixos do Doom ensinam o resto: estourar não pode derrubar | Passou do teto, a engine reduz ou adia e avisa. Nunca para | S2, P1–P3 |
| **Fatiar o caro** | Prática antiga de espalhar trabalho por quadros | Sondas, sombras paradas e caminhos: um número fixo por quadro ou passo | S2, P1, L5 |
| **Marcar em vez de limpar** | Quake grava o número do quadro no que está visível, sem zerar nada | Buffers e listas reaproveitados com a marca do quadro | C3, C4 |
| **Só o que mudou** | Mundo de desenho guardado e detecção de mudança do Bevy | **A CLE já tem detecção de mudança** (`changes.rs`), usada só pelo jogo: a engine passa a segui-la no desenho, nos caminhos, nas sondas e nas opções | C1, L5, S1, G3 |
| **Perguntar só a quem está perto** | Grade e partição do espaço | A física já tem a estrutura espacial, e a multidão leve já usa uma grade: raios e buscas passam por elas | L3, L5 |
| **Pedir e seguir** | No Bevy, carregar devolve um identificador na hora e a leitura corre ao fundo | Carga e subida ao fundo, com tela de carga. As regras nunca veem o "ainda não chegou": o que colide ou mede é esperado em um ponto fixo, para a mesma entrada dar o mesmo jogo | I1–I3, F5 |
| **Erro tem tipo e destino** | O Bevy 0.19 anuncia erros de desenho com política por erro, inclusive recriar o desenhista | Cada falha da placa decide: recriar, reduzir ou sair com mensagem gravada | F1–F6 |
| **Otimizar todas as dependências em desenvolvimento** | Guia oficial do Bevy | No modelo de jogo, `[profile.dev.package."*"]` com `opt-level = 3`, no lugar de citar uma por uma | D1 |
| **Medir a placa e ver no tempo** | Tempos de placa e Tracy no Bevy | Marcas de tempo do `wgpu` por passe no `cle profile`, com média e pior quadro | T1 |

### Orçamento de partida

Valores para começar, a calibrar com a fase 0.3. Não foram medidos.

| O que | Teto | Ao passar |
| --- | --- | --- |
| Quadro a 60 Hz | 16,6 ms | O `profile` aponta o passe que estourou |
| Sombras de lâmpada refeitas | 4 por quadro | As outras usam a imagem anterior |
| Sondas refeitas | 4 por quadro | O resto fica para os seguintes |
| Threads de carga | núcleos menos 1 | Fila |
| Lado de textura no pacote | 2048, ajustável pelo jogo | Reduz ao empacotar e avisa |
| Memória de vídeo | total sempre à vista | Aviso; descarte do que não se usa na troca de cena |

### O que não copiar

- **Desenho dirigido pela placa e recursos sem ligação (`bindless`).** Pela tabela do Bevy 0.16, o DX12 não tem o caminho completo, e o nosso plano da placa mostrou que o recorte pesa pouco.
- **Recorte por oclusão em duas fases.** O próprio Bevy o marca como experimental e avisa que pode ficar mais lento em cena pequena.
- **Sistemas em paralelo sem ordem fixa e grafo de desenho.** Complicam e põem em risco o mesmo jogo para a mesma entrada.
- **PVS.** Serve a mapa parado e fechado; a CLE tem de servir cena que muda.

Fontes: [Bevy 0.16](https://bevy.org/news/bevy-0-16/), [Bevy 0.19](https://bevy.org/news/bevy-0-19/), [preparo do Bevy](https://bevy.org/learn/quick-start/getting-started/setup/), [desenhista do Doom](https://fabiensanglard.net/doomIphone/doomClassicRenderer.php), [desenhista do Quake](https://fabiensanglard.net/quakeSource/quakeSourceRendition.php), [Crash Bandicoot](https://all-things-andy-gavin.com/2011/02/04/making-crash-bandicoot-part-3/). Do Bevy 0.19 só se leu o resumo das notas. A linha de fatiar o caro vem de prática conhecida, sem fonte conferida.

## Ordem

| Fase | Mudança | Achados | Aceite |
| --- | --- | --- | --- |
| 0.1 | Registro de erros e janela de aviso; erros da placa tratados; tamanho de textura conferido; placa de alto desempenho e limites menores como alternativa | F1–F6 | Toda falha deixa a causa; placa fraca abre ou explica |
| 0.2 | `opt-level = 3` em todas as dependências no modelo de jogo e validação só a pedido | D1, D2 | A mesma cena desenha mais rápido em desenvolvimento |
| 0.3 | `cle profile` com carga, memória, partes do processador, passes da placa, alocações e picos; três cenas | T1, todos | Cada achado vira número ou é descartado |
| 1.1 | Janela primeiro, carga em segundo plano com progresso, número fixo de threads | I1–I4 | Algo na tela logo após o duplo clique |
| 1.2 | Interpolação | R1 | Movimento uniforme em 60 e 144 Hz |
| 1.3 | Sondas em fatias; céu e gravação fora da thread do jogo | S1–S3, G1–G3 | Sem pico ao gravar ou com o sol andando |
| 1.4 | `cle pack` prepara os recursos: textura comprimida e reduzida; música aos poucos, imagens de efeito sob demanda, orçamento de memória | M1–M4 | Memória com teto conhecido |
| 2.1 | Raios pela estrutura espacial da física; consultas sem cópia; multidão leve por padrão onde couber | L1–L5 | Custo por inimigo não cresce com o número de objetos |
| 2.2 | Sombras: escolher pela tela, recortar por face, guardar o parado | P1–P3 | Cena parada: zero passes de sombra de lâmpada |
| 2.3 | Cena guardada, seguindo `changes.rs`, e animação instanciada, buffers reaproveitados | C1–C5 | Custo segue o que mudou |
| 2.4 | Profundidade primeiro, luzes por volume, shaders por uso, escala de resolução e perfis de qualidade | P4–P8 | Perfil pronto, sem código no jogo |
| 3 | Ferramenta: andamento da compilação e volta a partir de estado gravado | T2, T3 | Voltar não depende da duração da sessão |

R2 e R3 se revisam depois de 1.2 e 0.3. C6 e S4 entram se a medida mostrar peso.

## Limites desta leitura

- O peso de cada achado só a fase 0.3 dá. F1 explica um jogo que "fecha sozinho"; a causa de um fechamento relatado não é conhecida.
- A medida do [plano da placa](plano-gpu.md) mostrou que escolher o que se vê era fração mínima do quadro: levar recorte para a placa não é prioridade aqui.
- Mudar `get` e `each` muda a interface dos jogos: 2.1 acrescenta caminhos sem cópia e mantém os atuais.
- D1 deixa a primeira compilação mais pesada, e jogos já criados precisam da mesma linha no `Cargo.toml`.
- Não foram lidos a fundo: o interior da física, a busca de caminhos, `describe`, `modules`, partes dos shaders e a CI.
