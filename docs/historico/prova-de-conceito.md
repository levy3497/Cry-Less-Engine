# Prova de conceito da Cry Less Engine

> Registro histórico do ciclo indicado. Os comandos e limites refletem aquela revisão; consulte o [roadmap atual](../projeto/roadmap.md) para o estado da engine.

A T0.1 especifica o teste de aceitação do primeiro marco. O roteiro da T4.2 usa o cliente MCP local. Os nomes abaixo descrevem o comportamento esperado e servem como exemplos para o teste. O projeto segue os [princípios do projeto](../decisoes/0001-project-principles.md) e as [ferramentas para agentes](https://github.com/levy3497/Cry-Less-Engine/blob/c6b7a188f6f1cc2894898bb3f2c9d9bbd5ca97ab/docs/projeto/ferramentas-para-agentes.md).

## Entrada e operações

O contribuinte fornece o caminho local de um projeto mínimo de exemplo, válido e sem cenas, e um destino livre para a imagem. A demonstração usa a criação de cena para que o agente possa conferir o efeito de uma alteração sem editar arquivos internos. A cena só precisa durar até o fim da sessão.

Cada pedido identifica a versão do esquema, a operação e a requisição. Cada resposta repete esses campos e indica sucesso com dados ou falha com diagnóstico. Os identificadores retornados são estáveis durante a sessão e devem ser usados nos passos seguintes.

| Operação | Entrada | Resultado observável |
| --- | --- | --- |
| Abrir projeto | Caminho do projeto | Identificador do projeto e lista vazia de cenas |
| Criar cena | Identificador do projeto, nome `principal` e objeto `alvo` no centro | Identificadores da cena e do objeto, com nome e posição efetivos. A câmera padrão enquadra uma forma simples que contrasta com o fundo |
| Executar | Identificadores do projeto e da cena | Identificador da execução e estado em execução após renderizar o primeiro quadro |
| Consultar estado | Identificador da execução | Projeto, cena, objeto, nome, posição, estado da execução e contador inteiro de quadros renderizados desde o início |
| Consultar diagnósticos | Identificador do projeto | Lista de eventos da sessão, possivelmente vazia, com gravidade, operação, requisição, código, mensagem e execução quando aplicável |
| Capturar | Identificador da execução e destino da imagem | Imagem gravada, caminho, formato, largura e altura em pixels, identificadores da execução e da cena e número do quadro capturado |
| Encerrar | Identificador da execução | Confirmação de que a execução terminou |

Toda falha inclui código estável, contexto da entrada afetada, causa provável e ação sugerida. O erro deve vir na própria resposta mesmo quando o projeto ainda não abriu. Falhas de operações do projeto aberto também aparecem na consulta de diagnósticos.

## Validação em Windows e Linux

Repetir o roteiro em Windows, Linux com Wayland nativo e Linux com X11, verificando a conexão e o backend conforme o [ADR 0002](../decisoes/0002-mvp-platform.md). Usar a mesma revisão e o mesmo projeto de exemplo, em ambiente gráfico. Usar apenas a interface estruturada para operar a engine.

1. Abrir o projeto e criar a cena. Conferir a lista inicial e guardar os identificadores retornados.
2. Tentar executar uma cena inexistente. Conferir que a resposta identifica a referência inválida, sugere usar uma cena existente e não cria uma execução. Localizar o erro nos diagnósticos pela requisição.
3. Executar a cena criada sem reabrir o projeto. Consultar o estado e comparar os identificadores, nome e posição com os dados da criação. Confirmar que o contador é positivo e avança entre consultas sucessivas.
4. Capturar e consultar o estado novamente. Conferir que o quadro capturado está entre os contadores anterior e posterior, inclusive, na mesma execução. Abrir a imagem, verificar as dimensões declaradas e conferir se a forma aparece no centro sobre o fundo contrastante. Uma imagem só com o fundo reprova o teste.
5. Conferir que não há erros inesperados nos diagnósticos e encerrar a execução. Para um relato público, indique a revisão, o passo afetado e o resultado esperado, sem anexar dados brutos. O marco exige sucesso nos dois sistemas.

O contador comprova progresso. Não há limiar de FPS, tempo ou memória, nem exigência de imagens idênticas pixel a pixel.

## Fora do primeiro marco

Ficam de fora a criação do projeto do zero, persistência e recarga da cena criada, editor visual, importação de assets, física, áudio, animação, scripting, e integração com modelos de IA. O roteiro não exige execução sem janela. O transporte escolhido está registrado no [ADR 0005](../decisoes/0005-local-session.md).

## Reproduzir a demonstração via MCP

Siga os passos 1 e 2 do [guia de instalação](../guias/instalacao.md) em um clone Git limpo. Na raiz, com o desktop ativo e após compilar a revisão atual, execute:

```sh
node tools/mcp/demo.mjs
```

Para um ZIP ou ambiente sem Git, use `node tools/mcp/demo.mjs SHA_DA_REVISAO`, substituindo o marcador pelo SHA completo do commit compilado. O cliente não verifica se o binário está atualizado. Em Linux com as duas conexões disponíveis, use um dos comandos abaixo para exigir um display específico.

```sh
env -u DISPLAY EXPECT_DISPLAY=wayland node tools/mcp/demo.mjs
env -u WAYLAND_DISPLAY -u WAYLAND_SOCKET EXPECT_DISPLAY=x11 node tools/mcp/demo.mjs
```

O cliente verifica o projeto vazio, a cena `principal`, o erro intencional, a correlação dos diagnósticos, o estado do objeto `alvo`, o avanço dos quadros, a captura e o encerramento. Confere o cabeçalho PPM, o tamanho do arquivo e o contraste de três amostras próximas ao centro em relação aos cantos. Esse teste detecta uma imagem vazia, sem avaliar a fidelidade visual completa.

Cada execução gera uma pasta exclusiva em `target/evidence/`. O resultado `T4.2 OK` indica sucesso. A pasta contém os argumentos e respostas estruturadas em `calls.jsonl`, a captura PPM e, em caso de sucesso, `result.json` com revisão, ambiente, verificações e quadros. Guarde esses arquivos localmente. Podem incluir dados do dispositivo e do driver. Não os publique em issues ou commits. O teste usa um cliente determinístico do SDK, sem depender de um modelo de IA.

## Cobertura

O [workflow de CI](../../.github/workflows/ci.yml) é a referência para resultados automatizados por revisão. A CI gráfica em Linux usa renderização por software. O roteiro não estabelece uma meta de desempenho nem certifica hardware físico.
