# Empacotar um projeto

Na raiz do repositório, com Rust, o alvo `wasm32-unknown-unknown` e Python:

```sh
python -B tools/package-project.py examples/projects/systems ../systems-pacote
```

A saída não pode ter conteúdo. O comando compila um executável release próprio, abre sem janela a cena de startup e cada cena alcançável por troca, e copia:

- o executável;
- `project/` com `cryless.json`, a cena de startup e as cenas alcançáveis por ações de troca, os assets declarados e as licenças da raiz do projeto;
- `LICENSE` da engine e `THIRD-PARTY.txt`.

Para jogar, copie a pasta inteira e abra o executável. Ele usa a pasta `project/` ao lado dele, com os controles de `game play`: WASD, setas, teclas do projeto, R reinicia e Esc sai. Um projeto sem cena de startup ou inválido não gera pacote. Um arquivo removido depois impede a abertura antes da janela; o console mostra o arquivo e espera Enter.

`python -B tools/verify-package.py` confere o processo com três projetos de exemplo, inclusive a recusa de arquivo ausente, de cena alcançável inválida e de diretório não vazio. A decisão está no [ADR 0024](../decisoes/0024-project-package.md).

## Começar um projeto

```sh
cryless project new meu-jogo
cryless game play --project meu-jogo
```

O primeiro comando cria `cryless.json` e `scene-main.json` numa pasta nova ou vazia. No jogo, WASD move, E aproxima a câmera e Q afasta. Edite a cena e abra de novo. A decisão está no [ADR 0028](../decisoes/0028-new-project.md).
