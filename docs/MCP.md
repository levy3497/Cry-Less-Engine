# Conectar um agente à Cry Less Engine

Cada conexão inicia o adaptador MCP em Node.js e um processo Rust `cryless session`. Ambos usam [stdio](https://modelcontextprotocol.io/specification/2025-11-25/basic/transports). Não há porta aberta. A janela do jogo aparece na sessão gráfica do usuário que inicia o cliente.

## Preparação

Na raiz do repositório, com Rust estável e Node.js 22 ou superior com npm, execute uma vez após baixar o código ou alterar o lockfile:

```sh
cargo build --locked
npm ci --prefix tools/mcp --ignore-scripts
```

Cadastre um servidor stdio no cliente. Exemplo para clientes que aceitam `mcpServers`, substituindo os caminhos absolutos pelos seus:

```json
{
  "mcpServers": {
    "cryless": {
      "command": "node",
      "args": [
        "/repo/tools/mcp/server.mjs",
        "/repo/target/debug/cryless",
        "/repo/examples/projects/minimal",
        "/repo/target/captures"
      ]
    }
  }
}
```

No Windows use caminhos como `C:/repo/target/debug/cryless.exe`. Se o cliente não encontrar Node no PATH, use o caminho completo do executável em `command`. Reinicie a conexão após recompilar.

No Linux, alguns clientes filtram o ambiente ao criar o processo. Configure o cliente para repassar `XDG_RUNTIME_DIR` e `WAYLAND_DISPLAY` da sessão atual no Wayland, ou `DISPLAY` e, se usado, `XAUTHORITY` no X11. Sem isso as operações de projeto funcionam, mas `run_start` pode retornar `display`. Evite repassar o ambiente inteiro, que pode conter credenciais.

Use somente diretórios locais confiáveis. O projeto precisa de um arquivo regular `cryless.json` como [este manifesto](../examples/projects/minimal/cryless.json). O agente não fornece caminhos. O processo tem as permissões do operador, sem sandbox. Capturas podem consumir disco e não são removidas automaticamente.

## Uma sessão de exemplo

Faça uma chamada por vez. Use os IDs devolvidos em `structuredContent.data`. O resultado textual contém o mesmo JSON. Os comandos de início e consulta devolvem `status: "running"` e o encerramento devolve `status: "stopped"`. Falhas da engine trazem `isError`, `request_id` e `error` com código, causa e ação sugerida. Erros de argumentos rejeitados pelo SDK não chegam ao histórico da engine.

| Ferramenta | Argumentos | Efeito |
| --- | --- | --- |
| `project_open` | `{}` | Abre o manifesto e devolve `project_id`. |
| `scene_create` | `project_id` e `state` | Usa apenas o campo `state` do [exemplo](../examples/scenes/pair.json), sem aplicar `ops`. |
| `run_start` | `project_id` e `scene_id` | Aguarda o primeiro quadro e devolve `run_id`. |
| `run_state` | `run_id` | Consulta estado da execução, cena, câmera, objetos, quadro, display, backend e adaptador. |
| `run_capture` | `run_id` | Salva PPM 768 × 512 e retorna o nome relativo e o quadro. A imagem não é enviada pelo MCP. |
| `run_stop` | `run_id` | Fecha a janela e mantém a cena para novo início. |
| `diagnostics_list` | `{}` ou `project_id` | Lista os últimos 128 erros e a contagem de descartes, mesmo antes de abrir um projeto se o ID for omitido. |

Um projeto, uma cena em memória e uma execução por vez. Para trocar a cena, reconecte o cliente. Não há salvamento de cena nem edição ao vivo. A [CLI em lote](SCENES.md) continua disponível. A sessão Rust aceita até 65.536 bytes por linha JSON, excluindo LF ou CRLF. Esse limite se aplica ao pedido interno, após o SDK receber a mensagem MCP. O manifesto tem o mesmo limite em bytes.

## Verificação

Na raiz, rode `node tools/mcp/test.mjs target/debug/cryless` para testar o cliente sem GPU. Acrescente `--live` para executar o ciclo gráfico, incluindo a captura em diretório temporário. No Windows acrescente `.exe` ao nome do binário. No Linux, selecione [Wayland ou X11](DEVELOPMENT.md) pelo ambiente.

Para usar a engine sem Node, execute `target/debug/cryless session --project examples/projects/minimal --captures target/captures` e envie os [pedidos JSON por linha](superpowers/plans/2026-12-18-t4-session.md). Encerrar stdin termina a sessão.
