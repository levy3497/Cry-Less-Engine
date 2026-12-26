# Prova de IA

Mede se um agente consegue fazer jogos com a engine. São cinco pedidos pequenos; cada um tem testes escondidos que jogam o resultado, sem ninguém olhar. A prova não chama modelo nenhum: quem roda o agente é você.

| Tarefa | O que exige |
| --- | --- |
| `coleta` | andar, pegar, contar na tela e acabar |
| `porta` | paredes, chave, distância e o aviso de trancada |
| `conserto` | achar e corrigir o defeito de um jogo que já existe |
| `pausa` | título, menu, pausa e saída |
| `perseguir` | inimigo que dá a volta, dano com intervalo, fim e recomeço |

## Usar

Precisa de Python 3.12 ou mais novo e do que a [instalação](../docs/guias/instalacao.md) pede. Na raiz do repositório:

```sh
python bench/prova.py preparar ../tentativa-1
```

A pasta recebe uma cópia da engine, sem esta prova, e um jogo por tarefa com o `PEDIDO.md`. Abra o agente dentro da pasta de uma tarefa, com o MCP que já está no `.mcp.json`, e peça: "Faça o que está em PEDIDO.md". Quando ele parar:

```sh
python bench/prova.py corrigir ../tentativa-1/porta --agente nome-do-modelo --saida notas.jsonl
python bench/prova.py somar notas.jsonl
```

A nota é quantos testes passaram, e `falhas` diz o que cada um viu. A que mais vale é "jogos certos": os que passaram em tudo.

## Para a nota valer

- Um modelo varia de uma vez para outra: faça pelo menos três tentativas de cada tarefa, cada uma numa pasta nova.
- O agente não pode ver este repositório, nem no disco nem na internet: as respostas estão aqui. Diga na nota se ele tinha rede.
- Compare só notas da mesma engine e com o mesmo limite de tempo ou de custo, e anote os dois.
- O corretor compila e roda o código do agente neste computador. Se não confia no agente, use uma máquina separada.
- A nota mede regras, não beleza: aparência, som e modelos ficam de fora. Também não resiste a um agente que queira trapacear, como um jogo que se comporta diferente em teste.

## Mudar a prova

Cada pasta de `tarefas/` tem o `pedido.md`, os testes em `correcao.rs`, um `gabarito.rs` que passa em todos e, em `defeitos.json`, uma troca no gabarito que cada teste tem de pegar. `inicio.rs` é o jogo de partida, quando não é o do `cle new`.

```sh
python bench/prova.py conferir porta
```

Confere que o começo não passa, que o gabarito passa e que cada teste pega o seu defeito. Sem nome, faz todas. A [CI](../.github/workflows/prova.yml) roda isso quando a prova muda e a cada mudança da engine na `next`. O pedido tem de dizer tudo o que os testes cobram: se um agente falhar por algo que o pedido não disse, o erro é da prova.
