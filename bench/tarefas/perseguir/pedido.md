## Perseguição

- Uma parede, `wall`, em `[0, 4]`, de 6 m em x por 0,5 m em z, barra o jogador e o inimigo.
- O inimigo, `enemy`, começa em `[0, 8]` e persegue o jogador a 2 m/s, dando a volta na parede. Os dois têm 0,4 m de raio.
- A tela mostra "Vida: 3". Com o inimigo a menos de 1,2 m, o jogador perde 1 de vida; depois disso passa 1 s sem perder.
- Sem vida, aparece "Fim de jogo" e os dois param.
- Depois do fim, `r` recomeça: os dois voltam aos lugares, a vida volta a 3 e "Fim de jogo" some.
