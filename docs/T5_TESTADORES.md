# Teste da Cry Less Engine para a T5

O teste roda localmente e gera um JSON para você enviar diretamente a quem pediu a rodada. Você pode abrir o JSON e revisar os campos antes de compartilhar. Ele contém a revisão do código, plataforma, tipo de ambiente, backend, tipo de GPU e métricas de carga e captura. Os arquivos de log podem conter detalhes da máquina. Envie apenas o JSON `cryless-t5-*.json` indicado no final.

## Preparação

Use Git, Rust estável com Cargo, Node.js com npm e uma sessão gráfica aberta. O arquivo `docs/DEVELOPMENT.md` do projeto lista as dependências gráficas no Linux. Faça o teste numa cópia nova da engine para manter a revisão do runtime comparável.

```sh
git clone https://github.com/levy3497/Cry-Less-Engine.git
cd Cry-Less-Engine
git checkout --detach dbc9a52a05832b4121bdb1687266cf9ea9e6140e
```

Se você recebeu o pacote de coleta, extraia o conteúdo na raiz dessa cópia. Aceite a substituição de `tools/mcp/bench.mjs` pela versão do pacote. Depois, na raiz da engine:

```sh
npm ci --prefix tools/mcp --ignore-scripts
node tools/t5/report.mjs --environment native --backend vulkan
```

Use `--environment virtual` para uma VM. Para uma segunda rodada no Windows, você pode trocar `--backend vulkan` por `--backend dx12`. No Linux, rode da sessão gráfica que quer validar, Wayland ou X11. O relatório registra o servidor gráfico efetivamente usado e permite reconhecer adaptadores por software pelo tipo informado pela engine.

## Envio

Cada execução deixa um arquivo `cryless-t5-*.json` em `target/evidence/t5-reports`. Envie esse arquivo, inclusive se uma etapa do teste falhar. Se repetir o teste, envie também o JSON da segunda rodada. A pasta `local-logs` fica na sua máquina. O coletor não faz upload.

A bancada usa a mesma cena com 512 e 32.768 triângulos por passe e executa o roteiro de partida, incluindo 191, 192 e reset. O Windows usa contadores WDDM por processo. No Linux, o relatório usa métricas DRM quando o driver as fornece. Um valor `null` indica contador indisponível. [Documentação do kernel sobre métricas DRM](https://docs.kernel.org/gpu/drm-usage-stats.html)

Para comparar dois ou mais arquivos recebidos, rode na raiz do projeto:

```sh
node tools/t5/report.mjs --compare primeiro.json segundo.json
```
