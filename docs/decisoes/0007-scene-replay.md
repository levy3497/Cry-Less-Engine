# ADR 0007 — Reenvio do estado e integridade dos pedidos

> **Estado da implementação:** A representação compacta e edição por revisão foram ampliadas em [0040–0043](0040-ready-shapes.md). Este ADR trata de reenvio de cena, não do comando de replay do jogo de grade, removido pelo [0031](0031-remove-grid-game.md).

**Aceita em 18/12/2026.** Complementa [0004](0004-scene-state.md), [0005](0005-local-session.md) e [0006](0006-scene-meshes.md).

## Contexto

A promoção de f32 para f64 em Value tornou impossível reenviar uma malha de 500 faces. Mesmo com decimais curtos, clientes expandem expoentes. Na outra direção, transformar a linha em mapa antes de validar descartava chaves repetidas e podia escolher uma operação destrutiva. Veja o [contrato de reenvio](../historico/t5-malhas-e-replay.md#controle-p0).

## Decisão

Serializar o estado e a câmera emprestados diretamente no envelope de sucesso. Os metadados continuam dinâmicos. Na sessão, a thread de entrada valida a linha original como pedido tipado e extrai a correlação separadamente. A principal aplica a operação e serializa a resposta enquanto possui a cena. O canal limitado leva a linha pronta para escrita. O runtime não conhece Node, SDK ou IDs de transporte.

Preservar listas na saída e aceitar também Base64 de f32 little-endian na entrada de triângulos. O decodificador usa a crate base64 0.22.1, sem novas dependências transitivas, com blocos fixos por face. O mesmo modelo e validador atendem as duas formas. O prefixo identifica a codificação. É uma opção do esquema 1 para transportar o estado completo, sem arquivo, cache ou sessão obrigatória. Binários anteriores exigem listas.

## Garantia e custo

Para cenas válidas atuais, o reenvio compacto **sem ops**, com todas as malhas empacotadas, cabe em 65.536 bytes. A conta conservadora usa ASCII sem escapes opcionais, IDs de 64 bytes, 32 objetos com referências, 32 malhas, 1.024 faces, câmera completa e até 18 caracteres por número fora das malhas. Um f32 finito nestes intervalos pode ser escrito com até nove algarismos significativos e expoente curto. Use essa escrita se o cliente expandir demais os números.

As faces somam 49.152 caracteres mais 32 prefixos de seis. Substituir cada um dos 295 escalares restantes por 18 caracteres dá 64.557 bytes com o envelope CLI e 64.737 com `scene.create` e ambos os IDs externos de 64. São limites derivados da estrutura JSON, não tamanhos medidos em produção. Não há garantia para espaços, escapes adicionais, listas decimais arbitrárias ou lotes extras. Recalcular ao ampliar o esquema. Ver [recuperação](https://github.com/levy3497/Cry-Less-Engine/blob/c6b7a188f6f1cc2894898bb3f2c9d9bbd5ca97ab/docs/referencia/cenas.md#continuar-uma-edição-perto-do-limite).

A codificação pode aumentar malhas de inteiros pequenos. Por isso é opcional. Elevar o teto apenas deslocaria a falha. Arredondamento fixo perderia dados, e rejeitar de antemão toda cena cuja lista de saída excede o teto quebraria entradas existentes. O custo de serializar na thread principal, a leitura adicional da etiqueta de operação e a duplicação no SDK devem ser avaliadas se a serialização se tornar um gargalo. Reavaliar com edição persistente, novos atributos ou mudança de limites.
