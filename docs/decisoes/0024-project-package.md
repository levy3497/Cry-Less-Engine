# 0024 — Pacote genérico de projeto

> **Estado da implementação:** Integrada. O pacote também inclui cenas alcançáveis por ações de troca ([0046](0046-scene-change.md)). Consulte [empacotar](https://github.com/levy3497/Cry-Less-Engine/blob/c6b7a188f6f1cc2894898bb3f2c9d9bbd5ca97ab/docs/guias/empacotar.md).

- **Estado original:** Proposta
- **Data:** 2026-12-22

## Contexto e problema

Não havia como entregar um projeto a quem não tem o repositório. O único empacotador servia à rua de teste.

## Decisão

- Um pacote é o executável ao lado de uma pasta `project/`. Sem argumentos, o executável joga essa pasta como `game play --project`. A busca usa o diretório do executável, nunca o diretório atual. Sem a pasta, permanece o erro `invalid_command`.
- O modo pacote abre e valida o projeto antes de criar a janela. Falhas de leitura informam o arquivo em `error.file`, relativo ao projeto. Se a entrada for um terminal, o processo mostra o motivo e espera Enter. O mesmo vale para a execução sem argumentos sem pasta `project/`.
- `tools/package-project.py PROJETO SAIDA` monta o pacote. Ele valida a origem e a cópia sem janela, pela sessão local, e só então publica a saída. Saída com conteúdo é recusada.
- O pacote leva o executável, `cryless.json`, a cena de startup, os assets declarados, arquivos de licença da raiz do projeto, a licença da engine e os avisos de terceiros. Outros snapshots ficam fora.
- O executável do pacote é compilado à parte, com caminhos da máquina remapeados. No Windows o runtime C é estático.

## Alternativas consideradas

- **Comando Rust `project pack`:** dispensaria Python para o autor. Os avisos de terceiros dependem do Cargo, então o autor já precisa do repositório. Reavaliar quando houver distribuição de binários prontos, com avisos embutidos.
- **Arquivo único com o projeto embutido:** exige outro formato e leitura sem sistema de arquivos.
- **Caixa de diálogo nativa para erros:** exige dependência nova ou código `unsafe`.

## Consequências

- Quem gera o pacote precisa de Rust, do alvo WASM e de Python. Quem joga não precisa de nada disso.
- O console aparece junto com a janela no duplo clique.
- Executar `cryless` sem argumentos em um terminal passa a esperar Enter depois do erro.
- O pacote vale para o sistema e a arquitetura em que foi gerado.

## Critério para reavaliar

Necessidade de instalador, assinatura, ícone, console oculto ou pacote para outro sistema.
