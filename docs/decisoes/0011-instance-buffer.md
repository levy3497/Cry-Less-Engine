# 0011 — Capacidade de instâncias independente do transporte

> **Estado da implementação:** Integrada no escopo inicial. O layout e os limites abaixo são históricos; os ADRs [0014](0014-scene-budget.md), [0019](0019-local-materials.md) e [0037](0037-ambient-and-point-lights.md) ampliaram o buffer e os orçamentos.

Proposta original de 20/12/2026.

O esquema 1 limita a cena a 32 objetos e o shader antigo repetia esse limite. Aumentar o array manteria uma reserva fixa e não resolveria os limites de mensagens ou de geometria.

O passe recebe um buffer de leitura com 48 bytes de câmera, 48 por objeto e 48 de iluminação ao final. A contagem é exata em f32 até 2²⁴. A preparação aplica o menor limite entre tamanho de buffer e binding de armazenamento do dispositivo antes de alocar. A geometria e o controle de 65.536 bytes têm orçamentos separados. O esquema 1 mantém seus limites anteriores.

Instâncias contíguas da mesma malha usam uma faixa em uma chamada. O material atual é um atributo do objeto. Preservar a ordem evita alterar desempates de profundidade. Materiais com texturas ou pipelines próprios exigirão separar lotes. O piso procedural legado ainda percorre os objetos por fragmento. Medir custo em release antes de admitir cenas externas extensas.

Os campos públicos uniform_bytes e uniform_writes continuam medindo bytes lógicos e escritas dos parâmetros de cena. A troca de tipo de binding pode afetar hardware com poucos buffers de armazenamento. Para reverter, restaurar juntos a ligação, o shader e o limite interno. Os testes shared_instances_batch_without_duplicating_vertices e offscreen_pixels exercitam a preparação e a leitura de slots acima de 32.
