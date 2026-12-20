# ADR 0004 — Estado de cena e edições locais

- **Estado:** Aceita
- **Data:** 2026-12-18

## Contexto e decisão

A T3.1 exige que agentes controlem o que o renderizador desenha. Manter o modelo em [runtime.rs](../../src/runtime.rs), sem tipos gráficos. Uma cena contém um ID, câmera perspectiva e lista de cubos identificados com transformação local. A ferramenta recebe um estado e uma sequência ordenada de edições em [JSON](../referencia/cenas.md). Só publica o resultado após validar todas as operações. Inspeção não inicializa GPU. O renderizador envia os dados por buffer uniforme e usa profundidade para resolver objetos sobrepostos.

## Alternativas e consequências

Um ECS, uma hierarquia de entidades e um serviço persistente ainda não se justificam. A lista limitada mantém a busca linear previsível. O limite de 32 objetos mantém pequeno o buffer uniforme e o custo da sombra aproximada. É um limite desta versão, não uma meta de capacidade da engine.

Usar serde com derive (MIT ou Apache-2.0), já presente no lockfile, para validar tipos, campos e vetores sem duplicar o parser JSON. A serialização depende de serde, mas o transporte fica na ferramenta. O processo recebe dados por stdin e não interpreta arquivos citados pelo documento. Não existe isolamento para o operador local que escolhe o caminho de captura.

Reavaliar com novos tipos de geometria, cenas maiores, persistência ou operações em tempo real. A T4.1 deverá estabelecer o contrato de projetos e sessões, incluindo correlação de requisições. Este formato de edição não define o formato de assets.
