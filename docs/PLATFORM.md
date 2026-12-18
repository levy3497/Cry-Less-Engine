# Plataformas

## Alvos

Windows e Linux são os sistemas operacionais pretendidos. Versões mínimas, distribuições Linux e backends gráficos ainda não foram escolhidos.

## Requisitos de portabilidade

- Isolar chamadas específicas de sistema operacional atrás de interfaces de plataforma.
- Documentar recursos gráficos e de hardware necessários.
- Manter configuração e formatos de projeto independentes do sistema sempre que possível.
- Validar build e execução em ambos os alvos antes de declarar suporte.
- Distinguir suporte ao ambiente de desenvolvimento do suporte ao runtime distribuído.

## Pendências

- Versões mínimas de Windows e toolchain.
- Distribuições e bibliotecas de sistema Linux.
- APIs e backends gráficos obrigatórios e opcionais.
- Formato de empacotamento e estratégia de distribuição.
