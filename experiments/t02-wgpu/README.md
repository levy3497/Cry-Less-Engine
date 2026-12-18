# T0.2 — Comparação executável com winit e wgpu

**Decisão aceita em 18/12/2026 no [ADR 0002](../../docs/adr/0002-mvp-platform.md).** Usar winit 0.30.13 para a janela e wgpu 31.0.1 com WGSL para o desenho. Começar por Vulkan nos dois sistemas e conservar D3D12 como alternativa testada no Windows. A seleção automática de backend e a política de fallback continuam em aberto.

O caminho mais curto com miniquad funcionou para desenhar. A diferença decisiva para a Cry Less apareceu ao provocar falhas. Com DISPLAY apontando para um servidor inexistente, o [teste anterior](../t02-miniquad/main.rs) entrou em panic em XOpenDisplay (saída 101). Com winit, o aplicativo recebeu o erro e o converteu em JSON. Com wgpu, conseguiu recuperar inclusive a localização de um erro de WGSL. O custo adicional inclui mais dependências, integração de superfície e dispositivo e sincronização da leitura de buffers. A captura nova usa a API segura de wgpu.

Este [experimento](src/main.rs) usa pollster para aguardar as operações assíncronas e serde_json para serializar os resultados. O [manifesto](Cargo.toml) e o [lockfile](Cargo.lock) pertencem somente ao teste. O esquema JSON, o encerramento após três quadros e a escrita em disco são locais ao experimento.

## Execução observada

Rust 1.100.1 em perfil dev, x86-64. Mesma geometria, textura e amostras de cor da [primeira rodada](../../docs/T0.2.md). O teste desenha duas vezes com o mesmo pipeline, na superfície e em uma textura separada. Lê a textura do terceiro quadro. Isso evita exigir suporte a cópia direta da superfície, mas não comprova o conteúdo exibido pelo compositor.

| Ambiente | Backend | Resultado |
| --- | --- | --- |
| Windows 11 Pro 26300, Radeon integrada, driver 32.0.21045.35002 | Vulkan, D3D12 e OpenGL, separadamente | Saída 0 em todos, inclusive na repetição |
| Debian Bookworm, kernel 6.1.0-50-amd64 em QEMU, CPU virtual Nehalem, Xvfb, Mesa lavapipe (llvmpipe LLVM 15.0.6) | Vulkan | Saída 0 |
| Mesma VM, Mesa softpipe | OpenGL via wgpu | Saída 2, código device, Parent device is lost. Miniquad com GLX passou nessa VM |

As quatro combinações bem-sucedidas produziram PPM 256 × 192, 12.288 pixels coloridos, RGB [253,65,2] e [0,192,255] nas amostras internas e SHA-256 `e41d2ecc8ecf4fb6766d56acd452c737b00917eb633e21b97c72f63fc8719116`. O hash coincidiu com o original do miniquad. Outros drivers podem arredondar cores de modo diferente.

## Como repetir

Com Rust e linker nativos configurados, abrir esta pasta e executar `cargo build --locked`. No Windows usar `target\debug\gpu.exe`. No Linux usar `./target/debug/gpu` com servidor X11, bibliotecas X11 e xkbcommon e driver Vulkan instalado. Para software em Debian 12 x86-64, usar Xvfb, mesa-vulkan-drivers e libvulkan1. Exemplo em um display livre com o servidor já pronto:

```sh
DISPLAY=:1 VK_ICD_FILENAMES=/usr/share/vulkan/icd.d/lvp_icd.x86_64.json LP_NUM_THREADS=1 ./target/debug/gpu vk
sha256sum gpu.ppm
```

O executável escreve uma linha JSON em stdout. Bibliotecas podem registrar avisos em stderr. Conferir o código de saída antes de ler gpu.ppm, pois uma execução com erro pode deixar a imagem de uma execução anterior. Usar uma pasta de trabalho sem arquivos a preservar.

| Argumentos ou condição | Evidência esperada e observada |
| --- | --- |
| vk | Sucesso com adapter, backend, frame, colored e amostras nos dois sistemas |
| dx12 ou gl | Sucesso no Windows. No Linux foi exercitado gl com GALLIUM_DRIVER=softpipe e LIBGL_ALWAYS_SOFTWARE=1, com a falha registrada acima |
| none | Desabilita todos os backends. Código surface e saída 2 em ambos |
| vk bad-shader | Injeta o texto WGSL inválido oops. Código shader, linha 1, coluna 1, mensagem e ação em ambos, saída 2 |
| DISPLAY=:99 sem servidor, argumento gl | Código display e saída 2 no Linux |

Na execução local, o Windows usou Rust GNU e ferramentas de montagem do MSYS2 em pasta temporária. O Linux usou compilação cruzada com dependências do Cargo, rustc, rust-lld e bibliotecas Debian, seguida de execução do ELF no Linux. A primeira rodada não cobre compilação nativa Linux, GPU física Linux, Wayland, desempenho ou recuperação na mesma sessão. Os códigos de erro são definidos pelo protótipo. O texto bruto pode incluir caminhos locais. Ainda será necessário tratar falhas assíncronas e sanitizar diagnósticos antes de expô-los externamente.

## Verificação adicional de Wayland e da iGPU

Em 18/12/2026 o mesmo código atualizado informou a conexão real por raw-window-handle e o tipo de adaptador por wgpu. A aplicação avisa winit antes de apresentar cada quadro. O Windows detectou um Ryzen 7 7735HS com um único controlador Radeon, PCI 1002:1681. A [ficha do processador](https://www.amd.com/en/products/processors/laptop/ryzen/7000-series/amd-ryzen-7-7735hs.html) identifica a GPU integrada como Radeon 680M.

| Condição | display | device_type | Resultado |
| --- | --- | --- | --- |
| Windows, Vulkan e D3D12 | windows | IntegratedGpu | Saída 0 nas duas APIs |
| Weston sem servidor X, Vulkan | wayland | Cpu | Saída 0, três buffers enviados |
| Xvfb sozinho na seleção de display, Vulkan | x11 | Cpu | Saída 0 |
| Weston e Xvfb disponíveis, Vulkan | wayland | Cpu | Saída 0 |
| Socket Wayland inválido, sem DISPLAY | Erro display | Sem dispositivo | Saída 2 com JSON |

Cada sucesso repetiu o SHA-256 e os 12.288 pixels coloridos da primeira rodada. A VM usou Debian 12, QEMU, Weston headless com Pixman e Vulkan por CPU. O rastreamento do cliente confirmou três chamadas wl_surface.attach com wl_buffer, cada uma seguida de commit. Isso verifica a entrega ao compositor. A imagem de referência segue sendo lida da textura paralela.

Para repetir no Linux com o executável compilado, iniciar em terminal separado com XDG_RUNTIME_DIR privado e válido, Weston 10 e um socket livre. Manter o mesmo diretório de runtime nos dois terminais.

```sh
weston --no-config --backend=headless-backend.so --use-pixman --shell=kiosk-shell.so --socket=wayland-0 --width=256 --height=192 --idle-time=0
```

Depois de o socket aparecer, executar na pasta do experimento com o driver Vulkan escolhido. Usar um display livre para Xvfb e aguardar sua inicialização antes dos dois últimos comandos.

```sh
env -u DISPLAY WAYLAND_DISPLAY=wayland-0 WAYLAND_DEBUG=client ./target/debug/gpu vk 2>trace.log
grep -E 'wl_surface.*(attach|commit)' trace.log
sha256sum gpu.ppm
env -u DISPLAY WAYLAND_DISPLAY=socket-inexistente ./target/debug/gpu vk
Xvfb :1 -screen 0 640x480x24 -nolisten tcp &
env -u WAYLAND_DISPLAY DISPLAY=:1 ./target/debug/gpu vk
DISPLAY=:1 WAYLAND_DISPLAY=wayland-0 ./target/debug/gpu vk
```

Ainda faltam testes em desktop Linux com GPU, diferentes compositores, escala fracionária e redimensionamento. Este experimento usa tamanho fixo e encerra no terceiro quadro.
