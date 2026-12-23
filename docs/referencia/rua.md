# Rua de teste

Street é uma fixture técnica. Para movimento pelo teclado, use `cargo run --locked -- game play --project examples/projects/street`. Para controle comandado no pacote Windows, execute `./cryless.exe session --project project --captures shots --role player`. Envie um pedido JSON por linha, começando com

```jsonl
{"schema":1,"request_id":"1","op":"project.open"}
{"schema":1,"request_id":"2","op":"run.start","project_id":"street","scene_id":"avenue","control":"commanded"}
```

Substitua RUN pelo run_id recebido. Cada lote abaixo avança um segundo.

```jsonl
{"schema":1,"request_id":"3","op":"game.step","run_id":"RUN","round_id":1,"expected_step":0,"steps":60,"direction":"W"}
{"schema":1,"request_id":"4","op":"game.state","run_id":"RUN"}
{"schema":1,"request_id":"5","op":"run.stop","run_id":"RUN"}
```

Depois de um timeout, consulte game.state antes de reenviar uma ação. Para simular sem janela, adicione `"headless":true` ao segundo pedido. O perfil evaluator também admite run.capture.

Para criar uma variante, copie a pasta. Altere speed_mm_s no cryless.json, camera.position e a escala de um bloco em scene-avenue.json. Reabra em processo novo. O campo startup.snapshot identifica o nome do arquivo; o ID da cena vem do conteúdo. As colisões são explícitas e precisam acompanhar as alterações de geometria.

A rua usa cubos originais sob a licença MIT do projeto. Consulte LICENSE e THIRD-PARTY.txt. O pacote é local para testes. Para gerá-lo no repositório, execute python -B tools/package-project.py examples/projects/street PASTA_NOVA, conforme [Empacotar um projeto](../guias/empacotar.md).

O operador precisa controlar os arquivos e os argumentos do processo. Forneça ao jogador apenas o canal da sessão, sem escrita no projeto, sem acesso ao avaliador e sem acesso à conta de execução. Uma pessoa com acesso ao binário e ao sistema pode iniciar outra sessão como autor.

O urso geométrico original é gerado por examples/projects/street/checks/street-model.py sob a mesma licença MIT. O modelo contém uma articulação móvel na cabeça. A pose oscila com o tick da simulação, inclusive em neutral. Instâncias consecutivas começam com defasagem de 30 ticks. O orçamento de cena inclui o custo adicional de deformação por instância e o dispositivo limita os buffers. As coordenadas da CPU alimentam o mesmo buffer para cor e sombra. Para reproduzir a comparação, rode python examples/projects/street/checks/check-poses.py após cargo build --release --locked no Windows.

Em caminhada, game.step devolve audio com eventos do último lote. O cue `step`, declarado em `audio_cues` e citado em `walk.step_cue`, ocorre a cada 30 ticks com deslocamento, nas extremidades do ciclo de pose do urso. A saída toca um cue por vez, e lotes enviados mais rápido que o tempo real podem perder sons. O replay segue os eventos, inclusive sem dispositivo. Reset encerra o áudio pendente.

Em uma malha animada, material fur_shell usa três camadas até distância 5, uma entre 5 e 10 e nenhuma a partir de 10. fur_cards recorta um cartão por vértice até distância 10. Remova material para usar a pele simples. A comparação examples/projects/street/checks/check-fur.py mede diferenças na imagem e movimento em duas poses. run.state informa draws de cor e triângulos extras em fur. Esses dados não medem fragmentos processados por pixel nem tempo GPU.

Com sombras solares, o pelo usa um desenho extra por instância visível no nível de detalhe ativo. A profundidade usa a segunda camada de perto e a primeira a média distância ou os mesmos cartões recortados. A função de cobertura é compartilhada. examples/projects/street/checks/check-coat-shadow.py compara duas poses, isolando pixels escurecidos com a sombra ligada e inalterados sem sombra.

## Autoria e verificação

Para mudar a iluminação, altere state.sun.direction e intensity. A direção aponta no sentido da luz. O asfalto, as calçadas e as fachadas referenciam os materiais `road`, `paving` e `wall` em `state.environment.palette`. Os presets `asphalt`, `sidewalk` e `facade` não são mais aceitos. Mantenha a posição do ponto de apoio fora das superfícies elevadas.

Para substituir o personagem na cópia de autoria, use um GLB autocontido compatível com o subconjunto documentado em docs/referencia/mcp.md do repositório. A cena referencia primitive0. Mantenha o ID avenue, altere o caminho relativo em assets, incremente version no manifesto e copie a mesma versão para model.version no snapshot. Obtenha o novo model.sha256 com `(Get-FileHash project/assets/bear.glb -Algorithm SHA256).Hash.ToLowerInvariant()`. Um hash confirma os bytes esperados pelo snapshot. Só use projetos de origem confiável e registre as atribuições do novo modelo.

No repositório, rode `python examples/projects/street/checks/verify-street.py PASTA_NOVA` sobre o pacote original de confiança. A prova usa uma cópia temporária, compara os eventos de duas rodadas com as execuções gráficas, altera dados e verifica a falha por arquivo ausente. Exige desktop Windows com DX12 e Vulkan. Os arquivos de verificação ficam no repositório, fora do pacote.

O exemplo testa a cadeia de autoria e execução. A caminhada desloca o personagem com uma animação de cabeça. O protocolo recebe comandos W, A, S, D e neutral. Na sessão comandada, a janela não captura essas teclas diretamente; game play usa teclado. O controlador não simula gravidade, articulação de pernas ou física de corpo rígido.
