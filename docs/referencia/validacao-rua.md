# Validação local da rua

Street é uma fixture de geometria, caminhada, pose, pelugem e sombra. Não representa uma demonstração artística completa nem o limite de capacidade da engine. Consulte [rua](rua.md) para abrir e modificar o projeto.

## Reprodução

Compile com `cargo build --release --locked` e gere o pacote com o [empacotador](../guias/empacotar.md). No Windows, uma sessão gráfica com DX12 e Vulkan permite executar:

```sh
python -B tools/package-project.py examples/projects/street PASTA_NOVA
python examples/projects/street/checks/verify-street.py PASTA_NOVA
```

O verificador usa uma cópia temporária, executa passos repetidos, compara eventos e capturas, modifica dados sem recompilar e verifica casos de recurso ausente. A igualdade de imagens em um ambiente específico não estabelece igualdade entre GPUs.

## Renderização

Os scripts `check-poses.py`, `check-fur.py` e `check-coat-shadow.py` ficam em `examples/projects/street/checks/`. Compare poses, cobertura do pelo em diferentes distâncias e pixels de sombra em condições equivalentes. Não extrapole custo de GPU ou memória a partir da quantidade de instâncias. Para medições, siga o [tutorial de analytics](../guias/analytics.md).

O histórico lógico de áudio valida o cue e a reprodução headless; para saber se houve reprodução física, teste o dispositivo separadamente.

## Limites de segurança

O importador WebAssembly recebe bytes de assets e não caminhos. O processo nativo conserva a autoridade do operador; os papéis limitam o protocolo. Mantenha diretórios de captura, projeto e avaliador sob controle do operador. Consulte [ADR 0013](../decisoes/0013-import-isolation.md).
