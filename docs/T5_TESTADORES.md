# Teste da Cry Less Engine para a T5

O teste roda localmente e gera um JSON para você enviar diretamente a quem pediu a rodada. Você pode abrir o JSON e revisar os campos antes de compartilhar. Ele contém a revisão do código, plataforma, tipo de ambiente, backend, tipo de GPU e métricas de carga e captura. Os arquivos de log podem conter detalhes da máquina. Envie apenas o JSON `cryless-t5-*.json` indicado no final.

## Preparação

Use Git, Rust estável com Cargo, uma versão LTS do Node.js (20 ou superior) com npm e uma sessão gráfica aberta. Veja [as dependências do sistema](GETTING_STARTED.md) antes de rodar o teste. Use um clone limpo e não altere os arquivos da engine.

### Novas coletas: clone sem pacote

Use esta opção se você recebeu apenas o link do guia. A revisão abaixo já inclui o coletor e a versão correspondente da bancada.

```sh
git clone https://github.com/levy3497/Cry-Less-Engine.git
cd Cry-Less-Engine
git checkout --detach 6450066b97af3d80d78def5350182b9afd84a733
```

### Rodada anterior: pacote de coleta obrigatório

Use esta opção somente se precisar repetir a rodada anterior e já tiver recebido o pacote correspondente. O clone sozinho **não contém** o coletor nessa revisão. Se não tiver o pacote, use a opção de novas coletas.

```sh
git clone https://github.com/levy3497/Cry-Less-Engine.git
cd Cry-Less-Engine
git checkout --detach dbc9a52a05832b4121bdb1687266cf9ea9e6140e
```

Extraia o pacote na raiz desse clone e aceite a substituição de `tools/mcp/bench.mjs` pela versão do pacote.

## Execução

Depois de seguir **uma** das opções acima, rode na raiz do clone:

```sh
npm ci --prefix tools/mcp --ignore-scripts
node tools/t5/report.mjs --help
node tools/t5/report.mjs --environment native --backend vulkan
```

`--help` só confirma que o script está presente e pode ser executado; não testa a GPU.

Use `--environment virtual` para uma VM. Para uma segunda rodada no Windows, você pode trocar `--backend vulkan` por `--backend dx12`. No Linux, rode da sessão gráfica que quer validar, Wayland ou X11. O relatório registra o servidor gráfico efetivamente usado e permite reconhecer adaptadores por software pelo tipo informado pela engine.

## Envio

Cada execução deixa um arquivo `cryless-t5-*.json` em `target/evidence/t5-reports`. Envie esse arquivo, inclusive se uma etapa do teste falhar. Se repetir o teste, envie também o JSON da segunda rodada. A pasta `local-logs` fica na sua máquina. O coletor não faz upload.

A bancada usa a mesma cena com 512 e 32.768 triângulos por passe e executa o roteiro de partida, incluindo 191, 192 e reset. O Windows usa contadores WDDM por processo. No Linux, o relatório usa métricas DRM quando o driver as fornece. Um valor `null` indica contador indisponível. [Documentação do kernel sobre métricas DRM](https://docs.kernel.org/gpu/drm-usage-stats.html)

Para comparar desempenho, use relatórios da mesma revisão e com condições de teste equivalentes. Não misture as duas rodadas como se fossem a mesma referência. Para exibir os resultados lado a lado, rode na raiz de um clone que contém o coletor:

```sh
node tools/t5/report.mjs --compare primeiro.json segundo.json
```
