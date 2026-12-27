## Chase

- A wall, `wall`, at `[0, 4]`, 6 m in x by 0.5 m in z, blocks the player and the enemy.
- The enemy, `enemy`, starts at `[0, 8]` and chases the player at 2 m/s, going around the wall. Both have a 0.4 m radius.
- The screen shows "Vida: 3". With the enemy less than 1.2 m away, the player loses 1 life; after that 1 s passes without losing.
- With no life left, "Fim de jogo" appears and both stop.
- After the end, `r` restarts: both go back to their places, life goes back to 3 and "Fim de jogo" disappears.
