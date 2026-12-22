# Validação local da rua

O [guia da rua](rua.md) descreve o empacotamento e o protocolo. A verificação usa um processo separado e uma cópia descartável. Nenhum oráculo acompanha o jogador.

## Reprodução

- Windows. Foram aprovados 90 testes Rust padrão e quatro testes adicionais de desktop, áudio e renderização. O teste de pixels rodou em DX12 e Vulkan. Oito testes Python de replay passaram. MCP ao vivo e controle de resolução passaram nos dois backends.
- Ubuntu via WSL. Passaram os 92 testes Rust padrão. Os quatro testes que exigem dispositivos ficaram de fora.
- O ZIP de teste foi extraído em outra pasta sem Git. examples/projects/street/checks/verify-street.py conferiu abertura, restrição de edição, ticks repetidos, áudio por ID, replay, captura e ausência de GLB. A variante mudou velocidade, cor do GLB, versão, hash, escala de um bloco, luz e câmera sem recompilar. O SHA-256 do PPM coincidiu entre DX12 e Vulkan em cada caso. O teste não estabelece igualdade entre GPUs diferentes.
- O teste de áudio confirmou a entrega de amostras ao callback. A latência acústica permanece sem medição.

## Renderização

Execute os três `check-*.py` de `examples/projects/street/checks/` após cargo build --release --locked. Compare duas poses e confirme que o reset reproduz a primeira imagem. Verifique que o pelo acompanha o movimento de perto e desaparece a longa distância. Compare os pixels escurecidos pela sombra com e sem pelo em cada pose.

O perfil de GPU do passe de cor exclui a profundidade. A configuração limita a sombra a um desenho extra por instância ativa. A medição de overdraw e a validação de orçamento em outras máquinas continuam pendentes.

## Limites de segurança

O módulo de decodificação WebAssembly não recebe caminhos ou acesso a arquivos. O processo nativo ainda executa com a autoridade da conta local. Os perfis limitam o protocolo. Mantenha as pastas sob controle do operador e o avaliador fora do alcance do jogador. Consulte a [decisão de isolamento](../decisoes/0013-import-isolation.md).
