# Do download à primeira cena com um agente

A versão de desenvolvimento é compilada a partir do código-fonte. Você vai abrir uma janela de teste e conectar um cliente de IA que aceite servidores MCP locais por **stdio**. O cliente inicia o servidor quando precisa dele. Não é preciso abrir portas nem cadastrar uma chave na engine.

## 1. Preparar o computador

Instale [Git](https://git-scm.com/downloads), [Rust estável pelo rustup](https://rustup.rs/) e [Node.js LTS](https://nodejs.org/en/download) versão 22 ou superior com npm. Node é necessário apenas para o adaptador MCP. Para abrir a janela use um desktop gráfico com drivers Vulkan ou, no Windows, D3D12.

**Windows** — Instale [Visual Studio Build Tools](https://visualstudio.microsoft.com/downloads/) com a carga de trabalho *Desenvolvimento para desktop com C++* e o Windows SDK. Use a opção MSVC do Rust. Abra um novo PowerShell. Se o PowerShell bloquear `npm.ps1`, use `npm.cmd` nos comandos abaixo.

**Linux** — Abra o terminal dentro da sessão Wayland ou X11. No Ubuntu 24.04, instale também as ferramentas de compilação e bibliotecas de janela e Vulkan.

```sh
sudo apt update
sudo apt install git build-essential libwayland-client0 libxkbcommon0 libxkbcommon-x11-0 libx11-6 libx11-xcb1 libxi6 libxrandr2 libxcursor1 libvulkan1
```

O carregador Vulkan precisa de uma implementação compatível. Use o driver indicado pela distribuição para sua GPU. A validação em diferentes placas físicas continua pendente.

## 2. Baixar e compilar

No terminal, entre na pasta onde deseja guardar o projeto. Execute uma linha por vez.

```sh
git clone https://github.com/levy3497/Cry-Less-Engine.git
cd Cry-Less-Engine
rustup update stable
cargo +stable build --locked
cargo +stable run --locked -- info
npm ci --prefix tools/mcp --ignore-scripts
node --version
```

A primeira compilação baixa as dependências. O comando `info` deve imprimir JSON com `"ok":true`. Se preferir **Code → Download ZIP**, extraia o arquivo e abra o terminal na pasta que contém `Cargo.toml`. Comece em `rustup update stable`.

## 3. Testar antes de conectar o agente

Para abrir a demonstração Orbit, execute `cargo +stable run --locked -- scene`. Feche a janela antes de iniciar os testes MCP. Se estiver usando apenas a CLI, pode omitir Node e npm.

No Windows execute:

```powershell
node tools/mcp/test.mjs target/debug/cryless.exe
node tools/mcp/test.mjs target/debug/cryless.exe --live
```

No Linux execute:

```sh
node tools/mcp/test.mjs target/debug/cryless
node tools/mcp/test.mjs target/debug/cryless --live
```

O primeiro teste funciona sem janela. O segundo abre uma cena, captura uma imagem temporária e fecha a janela sozinho. Ambos devem imprimir `MCP OK`. Aguarde o fim do teste antes de continuar.

## 4. Conectar o agente

Na mesma pasta execute:

```sh
node tools/mcp/config.mjs
```

O comando imprime a configuração **local** com os caminhos absolutos já preenchidos. Guarde essa saída apenas na sua máquina. Ela pode identificar seu usuário e sua sessão gráfica.

1. Abra as configurações de MCP do seu cliente de IA. Escolha um servidor local **stdio** chamado `cryless`.
2. Se o cliente aceitar JSON com `mcpServers`, copie o resultado. Se já houver servidores, acrescente apenas a entrada `cryless` ao objeto existente. Se a interface usar campos separados, copie `command` para o executável, cada item de `args` em ordem como argumento separado e, no Linux, as variáveis de `env`.
3. Salve e reconecte o cliente. Confira se aparecem as [ferramentas do servidor](MCP.md), como `project_open`, `scene_create` e `run_start`. Não execute `server.mjs` à mão. O cliente gerencia a entrada e a saída do processo.
4. Se mover a pasta ou trocar de sessão gráfica, gere a configuração novamente.

## 5. Pedir a primeira cena

Em uma conexão nova, envie esta mensagem ao agente:

> Use o servidor cryless. Abra o projeto com project_open e use o ID retornado em scene_create. Para state, use o JSON abaixo. Inicie a cena com run_start, consulte run_state, faça uma captura com run_capture e consulte diagnostics_list. Informe o quadro e o nome do arquivo. Termine com run_stop.

```json
{"id":"principal","camera":{"position":[3,3,6],"target":[0,0,0],"fov_y_degrees":40},"objects":[{"id":"alvo","transform":{"position":[0,0,0],"rotation_degrees":[0,0,0],"scale":[1,1,1]}}]}
```

A imagem fica em `target/captures/`. Abra o arquivo PPM em um visualizador compatível, como o GIMP. Você deve ver um cubo texturizado no centro. O agente recebe o nome do arquivo e os metadados. A cena fica em memória até a desconexão.

## 6. Repetir a demonstração completa

Na raiz de um clone Git, execute:

```sh
node tools/mcp/demo.mjs
```

Se você baixou **Download ZIP**, informe como argumento o SHA completo de 40 caracteres do commit que você baixou e compilou. Substitua `SHA_DA_REVISAO` pelo valor que aparece no GitHub para esse commit (não use o SHA de uma versão mais recente):

```sh
node tools/mcp/demo.mjs SHA_DA_REVISAO
```

Sem o argumento, o script tenta ler o SHA com Git e falha em um ZIP. O cliente inicia outra sessão e salva uma captura e o histórico das chamadas em `target/evidence/`. O resultado esperado é `T4.2 OK`. O [roteiro de validação](PROOF_OF_CONCEPT.md) detalha o teste para cada ambiente.

## Se algo der errado

| Sintoma | Como resolver |
| --- | --- |
| Comando não encontrado | Reabra o terminal e confira `cargo --version`, `node --version` e `npm --version`. |
| Erro de linker | Confira as ferramentas C++ e o SDK no Windows ou `build-essential` no Linux. |
| Nenhuma ferramenta | Confira se o cliente aceita stdio local. Repita o teste sem janela e gere novamente a configuração. |
| `display` ou falha ao criar janela | Execute o teste gráfico no desktop. No Linux confira se o cliente recebeu as variáveis de ambiente geradas no passo 4. |
| `already_open` ou `scene_exists` | Reutilize os IDs ou reconecte o servidor para iniciar outra sessão. |
| Falha na captura | Confira permissão de escrita e espaço em disco no diretório de destino. |

Para atualizar uma cópia limpa clonada com Git, feche o servidor, execute `git pull --ff-only`, repita a compilação e a instalação pelo npm e reconecte o cliente.
