# 0036 — Progresso salvo

> **Estado da implementação:** Integrada no escopo de nomes salvos; não representa um savegame completo.

Estado original: Proposta, 2026-12-22.

## Contexto

Um jogo não guardava nada entre aberturas.

## Decisão

- `actions.*.save` guarda um nome. `texts[].saved` mostra a linha quando o nome está guardado. Até 32 nomes por programa.
- R não apaga o progresso.
- Só quem joga no teclado (`game play` e o pacote) lê e grava. Sessão, `game auto` e testes começam vazios, para dar o mesmo resultado em qualquer computador.
- O arquivo fica na pasta de dados do usuário, por ID de projeto, porque a pasta do pacote pode não permitir escrita: `%LOCALAPPDATA%\CryLessEngine\<id>\progress.json` no Windows e `$XDG_DATA_HOME/cryless/<id>/` no Linux. `CRYLESS_DATA_DIR` troca a pasta.
- Arquivo corrompido, grande demais, de outro projeto ou de schema desconhecido não impede abrir, gera um aviso no console e não é sobrescrito.

## Alternativas

Gravar dentro do pacote falha em pasta protegida e mistura o progresso de quem joga com o projeto. Um estado livre em JSON daria ao projeto mais poder, mas pede regras de leitura que nenhum jogo atual precisa.

## Limites

Dois projetos com o mesmo ID dividem o progresso. Não há comando para apagar; apague o arquivo.
