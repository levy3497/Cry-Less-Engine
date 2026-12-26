# Plano: levar trabalho para a placa de vídeo

Proposta. Nada aqui é contrato atual. Detalha o item "Muita gente na tela" do [roadmap](roadmap.md).

## Hoje

| Trabalho, a cada quadro | Onde | Cresce com |
| --- | --- | --- |
| Matrizes dos ossos de cada pose nova (`model.rs`) | processador | poses × ossos |
| Vértices de cada pose nova (`skin.wgsl`) | placa | poses × vértices |
| Lista de instâncias montada inteira, com o que a câmera e as sombras veem | processador | objetos |
| Envio das instâncias que mudaram | processador | mudanças |
| Emissores de partículas; cada partícula é da placa | processador | emissores |
| `Beam` | processador | quantos há |
| Lâmpadas que alcançam cada parte da tela (`render/tiles.rs`) | processador | lâmpadas |
| Céu de `atmosphere`, quando o sol muda (`render/air.rs`) | processador | tamanho da imagem |
| Sondas de luz, desenho, sombras, efeitos de imagem | placa | pixels e triângulos |

`skin.wgsl` e `cull.wgsl` são os shaders de cálculo (`compute`). O cálculo faz parte do que o Vulkan e o DX12 têm em qualquer placa que a engine aceita, então não há caminho antigo de reserva.

## Regras que valem em todas as etapas

- A placa só desenha. Física, caminhos, regra de jogo, `describe`, consultas e arquivo salvo ficam no processador, e **nada volta da placa para o estado do jogo**.
- A mesma cena dá a mesma imagem na mesma máquina. Entre placas diferentes, a comparação tem tolerância.
- O trabalho novo substitui o antigo no desenho; não vira opção do jogo. A pose no processador continua para quem lê triângulos.
- Cada etapa só começa se a medida mostrar que ela importa, e só entra se for mais rápida num PC fraco. Se não for, registra-se o resultado e ela não entra.
- Medidas da máquina de alguém não são publicadas. No repositório ficam contagens (iguais em qualquer máquina) e o teste que mede.

## Etapa 0: medir (feita)

`a_heavy_scene_is_counted_and_timed`, em `render/mod.rs`: 50 modelos em poses diferentes, 2000 caixas, 100 lâmpadas e um emissor de partículas. Conta três quadros (o primeiro, um em que todos os modelos se movem e um parado) e mostra os tempos da montagem da cena e do quadro inteiro. As contagens aparecem no log da CI; para ver também os tempos:

```text
cargo test -p cryless-engine --release --locked a_heavy_scene -- --ignored --nocapture
```

Antes das etapas 1 a 4, na CI:

| Quadro | Poses | Vértices calculados no processador | Bytes de poses enviados | Instâncias enviadas | Chamadas de desenho |
| --- | --- | --- | --- | --- | --- |
| Primeiro | 50 | 63000 | 4377600 | 4050 | 158 |
| Todos os modelos se movem | 50 | 63000 | 4377600 | 4050 | 158 |
| Parado | 0 | 0 | 0 | 4050 | 158 |

Depois delas:

| Quadro | Poses | Vértices calculados na placa | Bytes de poses enviados | Instâncias enviadas | Chamadas de desenho |
| --- | --- | --- | --- | --- | --- |
| Primeiro | 50 | 63000 | 11200 | 2050 | 157 |
| Todos os modelos se movem | 50 | 63000 | 11200 | 0 | 157 |
| Parado | 0 | 0 | 0 | 0 | 157 |
| Uma caixa se move | 0 | 0 | 0 | 1 | 157 |

Os tempos num PC fraco não foram medidos.

O pedido original:

- Um teste ignorado que monta uma cena pesada (muitos modelos animados em poses diferentes, muitos objetos, partículas) e mede separadamente a montagem da cena e o quadro inteiro. `skin_time` já mede a pose.
- Contagens em texto: poses calculadas, vértices calculados, instâncias enviadas e chamadas de desenho.
- **Aceite:** a mesma cena dá as mesmas contagens em duas execuções, e há um número de antes para cada etapa abaixo.

## Etapa 1: índices nos modelos (feita)

Os índices de todas as partes e níveis vão uma vez por modelo, seguidos dos mesmos com os triângulos virados.

Desenhar os modelos com buffer de índices em vez de triângulos expandidos. Partes espelhadas usam uma segunda lista, com os triângulos virados. Não usa shader novo, já reduz o trabalho do processador e é o que a etapa 2 precisa.

- **Muda:** `render/scene.rs` (`Mesh`, `Posed`), o desenho em `render/mod.rs` e sombras.
- **Aceite:** mesma imagem; menos bytes enviados por pose.

## Etapa 2: pose dos vértices na placa (feita)

A esfera de cada pose sai de uma caixa por osso e pode ser um pouco maior que a exata. Perto de um limite, um modelo pode contar como visível, ou trocar de nível de detalhe, um pouco antes ou depois do que antes. `describe` e o desenho usam a mesma esfera.

Um shader de cálculo move os vértices **uma vez por pose e por quadro** e grava um buffer que todos os passes usam, no formato de hoje. O processador calcula só as matrizes dos ossos.

Escolhido em vez de mover os vértices no shader de vértices porque a câmera, cada cascata e cada face de lâmpada repetiriam a conta, o que pesa numa placa fraca, e porque os shaders de desenho não mudam.

- **Entra:** vértices em repouso, juntas e pesos, enviados uma vez por parte; matrizes dos ossos e matrizes das normais (escala desigual), por pose.
- **Cuidados:**
  - O raio e o centro de cada pose, usados no recorte e nas sombras, saem hoje dos vértices prontos. Passam a sair de um raio por osso, calculado ao carregar. O raio pode ficar maior que o real, nunca menor.
  - Normal de ossos que se anulam usa o osso mais forte, como hoje.
  - `pose_rate` e a divisão de uma pose entre modelos continuam.
  - Um adaptador sem shader de cálculo precisa dar erro claro ou manter o caminho antigo; verificar quais são suportados antes.
- **Aceite:** em cada modelo de `fixtures`, posições da placa iguais às do processador dentro de uma tolerância pequena (leitura de volta **só no teste**); imagem e sombras sem diferença visível; `describe` idêntico.

## Etapa 3: parar de refazer o que não mudou (envio feito)

O buffer das instâncias é mantido, e só vai para a placa o que difere do quadro anterior. A lista ainda é montada inteira no processador e comparada: evitar isso com `changes.rs` fica para quando a medida mostrar que a montagem pesa.

Antes de levar para a placa, não repetir: as instâncias de objetos parados ficam num buffer mantido, e só o que mudou é reescrito (`changes.rs` já marca mudanças).

- **Aceite:** numa cena parada, nenhuma instância é reenviada; mover um objeto reenvia só o dele; imagem idêntica.

## Etapa 4: partículas na placa (feita)

Cada emissor é uma chamada de desenho. A ordem de criação e o limite de 2000 por emissor continuam.

A posição de cada partícula já é uma conta só de emissor, passo e número. O shader de vértices pode fazê-la a partir do número da instância. O sorteio passa a ser um hash de inteiros de 32 bits: os desenhos das partículas mudam uma vez, sem compatibilidade a manter.

- **Aceite:** o processador não cresce com a quantidade de partículas; duas execuções dão a mesma imagem. `Beam` fica no processador até alguma medida pedir.

## Etapa 5: recorte e lâmpadas por cálculo (recorte feito por decisão do mantenedor)

A medida abaixo não mostrou ganho na conta de recorte, e o mantenedor decidiu trazer o recorte mesmo assim. **O tempo com ele ainda não foi medido, nem num PC fraco.** As lâmpadas continuam no processador.

Com 1000 formas ou mais, `cull.wgsl` escolhe as instâncias que a câmera e as três cascatas veem, na mesma ordem de antes, e o desenho é indireto: uma chamada por malha e textura em cada passe. A lista não muda mais de ordem quando a câmera anda, então nada é reenviado por isso. Com menos formas, nas sombras de lâmpadas, nas sondas ou numa placa sem `INDIRECT_FIRST_INSTANCE`, quem escolhe é o processador. `describe` conta sempre pela conta do processador. Não há recorte do que está escondido atrás de outra coisa.

O que a medida disse:

`choosing_time`, em `render/mod.rs`, mede com até 16000 objetos e até 1600 lâmpadas. Escolher o que se vê e que lâmpadas alcançam cada parte da tela é uma fração mínima do quadro: levar isso para a placa não o deixaria mais rápido. O que pesava era montar a lista de instâncias, que procurava cada objeto pelo id várias vezes por quadro. Agora os componentes são lidos em blocos, sem procurar por id, também em `World::each`; a memória da lista passa de um quadro para o outro, pois pedir memória nova custava mais que preenchê-la; e com `World::multithread` as formas são divididas entre os núcleos quando são muitas. Se a lista voltar a pesar, o próximo passo é não a refazer inteira (etapa 3).

```text
cargo test -p cryless-engine --release --locked --lib choosing_time -- --ignored --nocapture
```

A proposta era:

Só com milhares de objetos ou centenas de lâmpadas na medida da etapa 0: um shader de cálculo escolhe o que a câmera vê (desenho indireto) e que lâmpadas alcançam cada parte da tela.

- **Aceite:** mesma imagem; `describe` continua contando desenhados e recortados pela conta do processador.

## Fora deste plano

- Física, navegação e regra de jogo na placa: quebraria a repetição.
- Céu na placa: só se um jogo animar o sol e a medida mostrar o custo.
- Traçado de raios.

## Prompt para executar

Cole para um agente, na raiz do repositório:

```text
Leia AGENTS.md, CONTRIBUTING.md e docs/projeto/plano-gpu.md.

Execute a PRIMEIRA etapa do plano que ainda não entrou em origin/next, e só ela.

- Branch e worktree próprias, de origin/next. PR contra next.
- Antes de mudar código, meça o que a etapa quer melhorar. Sem ganho num PC
  fraco, não mude o desenho: relate e pare.
- A placa só desenha. Nada volta dela para o estado do jogo. describe, física,
  consultas e save continuam no processador.
- Mesma cena, mesma imagem. Compare a imagem antes e depois.
- Reaproveite o que existe. Sem opção nova para o jogo, sem caminho duplicado
  além do que os testes e as consultas precisam.
- Testes pesados ficam na CI; aqui, formate, compile com clippy -D warnings (com
  e sem cryless-engine/effects) e rode só o que a etapa exige.
- Não publique caminhos, dados pessoais, logs brutos nem medidas da máquina.
- No PR: o que mudou, contagens antes e depois, o que não foi verificado.
  Atualize docs/projeto/plano-gpu.md marcando a etapa.
```
