# Ajude a testar a Cry Less Engine

O projeto precisa de resultados de computadores diferentes. Um teste rápido de build, execução e captura já ajuda a descobrir problemas que a CI por software não cobre.

## 1. Prepare a versão

Siga o [guia de instalação](instalacao.md) para instalar Rust, o alvo WASM e as dependências do seu sistema. Instale Python 3.11 ou superior para o coletor. Clone a versão de desenvolvimento:

```sh
git clone --branch next https://github.com/levy3497/Cry-Less-Engine.git
cd Cry-Less-Engine
rustup target add wasm32-unknown-unknown
cargo build --release --locked
git rev-parse --short HEAD
```

Se preferir testar `main`, clone sem `--branch next` e anote a revisão. Não misture relatórios de revisões diferentes.

## 2. Execute o teste rápido

Abra um terminal no desktop gráfico. Os arquivos de coleta não devem ser enviados ao GitHub.

**Windows (PowerShell):**
```powershell
.\target\release\cryless.exe game play --project examples/projects/reach
python tools/benchmarks/analytics.py collect --binary target/release/cryless.exe --backend dx12 --scenario orbit --frames 60 --warmup 1 --runs 3 --output target/analytics/teste-dx12.json
```

**Linux:**
```sh
./target/release/cryless game play --project examples/projects/reach
python3 tools/benchmarks/analytics.py collect --binary target/release/cryless --backend vulkan --scenario orbit --frames 60 --warmup 1 --runs 3 --output target/analytics/teste-vulkan.json
```

Em Reach, use WASD para mover, E junto à meta, R para reiniciar e Esc para sair. O coletor abre e encerra seus próprios quadros de teste. Deixe a janela visível. Se uma coleta falhar, anote a mensagem de erro sanitizada; não é necessário insistir.

No Windows, quem tiver Vulkan disponível pode repetir com `--backend vulkan` e outro nome de saída. Se não houver GPU ou desktop gráfico, ainda é possível executar `cargo test --workspace --locked` e relatar o resultado, identificando que a parte gráfica não foi testada.

## 3. Envie o resultado

O mantenedor pode receber o relatório JSON **em privado**, depois de você verificar os campos. Não publique inventário do computador, caminhos pessoais, logs brutos ou o arquivo de analytics. Abra um [feedback de teste](https://github.com/levy3497/Cry-Less-Engine/issues/new?title=%5BTeste%5D%20) para registrar sucesso ou falha. Para um bug reproduzível, prefira o [relato de problema](https://github.com/levy3497/Cry-Less-Engine/issues/new?template=bug_report.md). Copie o resumo abaixo na issue. O formulário dedicado ficará disponível quando este conteúdo chegar à branch principal.

```text
Branch/revisão:
Sistema e backend: Windows/DX12 ou Linux/Vulkan
Build: passou / falhou
Abertura, movimento e reset: passou / falhou / não testado
Analytics: coletou / falhou / não testado
Reprodução mínima e resultado esperado/observado:
```

Não precisa ter um problema para ajudar: confirme também quando a execução funcionar. Para comparar versões e interpretar as métricas, abra o [tutorial completo de analytics](analytics.md). A coleta local mede aquele cenário, não estabelece desempenho em outros computadores.
