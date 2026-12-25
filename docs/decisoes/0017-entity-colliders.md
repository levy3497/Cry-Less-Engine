# 0017 — Colisores por entidade e controle cinematico

> **Estado da implementação:** Primeira fatia cinemática integrada. Os ADRs [0039](0039-dynamic-bodies.md), [0048](0048-patrol.md), [0049](0049-game-logic.md) e [0050](0050-actor-movement.md) acrescentaram corpos dinâmicos, patrulha, gatilhos por objeto, queda e pulo.

Controle cinemático integrado em #37. Complementa os ADRs 0015 e 0016.

## Decisao e biblioteca

O estudo isolado em `tools/physics-spike` comparou Parry e Rapier com a mesma geometria sintetica, no Windows e Linux. Parry resolveu queries, mas nao fornece sozinho controle de personagem. Usar o controlador Rapier existente evita escrever um solver para deslizamento/rampa. A dependencia direta e apenas Rapier, com commit e features fixados; Parry e transitivo, fixado na mesma revisao do estudo. Avian foi referencia de agenda/eventos, sem importar Bevy. Sem FFI, viewer, rigid bodies, troca de wgpu/winit ou biblioteca matematica da CLE.

Rapier Apache-2.0 `475caa3ff4646fd9a796b67d14116256f4962bc7`; Parry Apache-2.0 `b3c3584ce9be9bf6edb821fd7548b817087131ff`. As features sao dim3/f32/std/enhanced-determinism, sem parallel/serialization/debug render. O lockfile anterior foi conservado ao resolver as dependencias novas. A toolchain minima declarada das transitivas e pelo menos Rust 1.90, sem afirmar MSRV executado. Nao ha dependencia com links nativos neste recorte; desempenho/memoria pessoais permanecem em evidencia privada. As cotas de admissao sao estimativas, nao RSS/VRAM.

## Contrato de dados e posse

`state.physics` e opcional: actor (ID da entidade), speed_m_s entre 0.001 e 600, e colliders (1..32). Cada collider declara entity, kind static/kinematic/sensor e shape box/sphere/capsule. Shapes usam half_extents_m, radius_m e half_height_m (capsule: meia-altura do segmento, sem hemisferios). `offset_m` local assume zero; enabled assume true, group assume1 e mask assume u32::MAX. Cada par precisa satisfazer os dois filtros. Entity precisa existir e ser unica na lista. Ha um unico actor cinematico habilitado. Malha compartilhada nao compartilha collider, e entidade sem collider e atravessavel.

Unidade comum: metros, Y para cima, tick fixo1/60s. A pose usa o Transform autoral. Rotacao aplica X, depois Y, depois Z, como o shader; o adaptador converte arrays para o tipo matematico do backend. Escala uniforme positiva e convertida em formas e offset; escala nao uniforme e rejeitada. Dimensoes convertidas ficam ate100m e offset convertido ate100m por eixo. Origem autoral permanece no intervalo +/-1000m. Collider pode se estender alem desse intervalo pelo offset/raio: a fronteira controla a origem da entidade.

O controlador recebe a direcao mantida de game.step, deslocamento speed/60 e probe vertical fixo de0.003m/tick para contato com piso/rampa. Esse probe nao e gravidade ou dinamica rigida. Nao ha aceleracao, massa, salto ou rotacao durante a simulacao. Contato tem offset0.001m; tolerancia de testes0.002m. Penetracao inicial em solido alem da tolerancia e rejeitada antes de iniciar a execucao; sensores podem sobrepor inicialmente.

A recuperação de penetração do Rapier é aplicada à pose candidata antes da publicação. Ela corrige sobreposições residuais, como o contato quase tangente ao piso. Registros de contato continuam descrevendo os impactos da varredura, que incluem ponto e distância.

O deslocamento pedido respeita a fronteira da origem. Se a reprojecao em uma rampa produzir origem fora do limite, descartar o movimento inteiro daquele tick, conservar a pose anterior e publicar world_boundary. Nao fazer clamp da pose atraves de um solido. Obstaculos sao estaticos neste recorte. Somente a fase fisica escreve a pose do actor transitorio; a cena autoral continua parada. A composicao opcional com program e definida no ADR0018, preservando move_to visual como teleporte explicito e posse exclusiva de poses com collider. Rules e o controlador de caminhada antigo continuam separados.

## Eventos, reset e seguranca

IDs textuais sao mapeados a handles internos; nenhum indice/handle de Rapier entra no protocolo. Revisao de cena e run_id continuam invalidando operacoes antigas. Reset restaura pose, tick, sensores e incrementa geracao do historico. Dados de physics sao persistidos no snapshot de autoria, mas nao o mundo ou handles internos.

Por tick: validar progresso/entrada -> calcular controle -> aplicar pose -> contatos ordenados por ID -> sensores -> historico -> apresentacao. Contact publica entity/other, normal mundial do obstaculo, point_m mundial e distance_m ate o impacto no segmento de cast correspondente; o ultimo nao e tempo desde o inicio do tick. Os witness1/normal1 do QueryPipeline de Rapier ja estao no mundo. Sensores usam segmentos do caminho efetivo do controlador, inclusive antes/depois de deslizamento; atravessar inteiramente um sensor produz enter e exit no mesmo tick, sem bloquear. Eventos fisicos sao distintos de signal declarativo.

O envelope do ultimo lote retém ate128 registros, com events_dropped explicito. O historico com cursor mantem a cota1024 e sua politica de perda do ADR0016, com kinds physics e physics_move. Contatos fisicos tem payload tipado com kind contact/sensor_enter/sensor_exit/world_boundary. Nenhuma consulta de evento avanca o mundo ou toca audio. Sem IO, GPU, janela ou dispositivo de audio na execucao headless.

Admissao cobra reserva fixa e estimativa por collider no budget existente, alem do limite32. JSON e IDs sao validados antes da criacao. Alteracao invalida nao publica cena; passos invalidos e run_id obsoleto nao mudam a pose. Sem importacao nativa de assets: as formas sao dados primitivos e a fronteira WASM do catalogo permanece.

## Verificacao e migracao

O projeto sintetico kinematic, os testes unitarios e `tools/verify-physics.py` provam collider independente de material/camera/malha, high speed, sensores varridos, reset, entrada invalida, papéis e mesmo historico com entradas mantidas em lotes1/2/60. O script copia binario/conteudo para fora do checkout e oferece opcao Vulkan com captura, movimento visivel e pixels restaurados no reset. Jobs existentes executam as provas; isso nao prova GPU fisica ou audio real.

Campo opcional no contrato atual: projetos anteriores permanecem validos; binarios antigos rejeitam explicitamente um projeto que usa physics. Nao converter automaticamente terrain: 60000 unidades antigas correspondem a1m, mas o ponto antigo e um corpo com volume tem comportamento diferente. Replays e projetos Switches/Inspection permanecem gates. Esta entrega e controle cinematico com colisao3D, nao fisica rigida completa ou engine de producao.
