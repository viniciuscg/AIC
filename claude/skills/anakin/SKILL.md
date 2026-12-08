---
name: anakin
description: Comandos para operar o AIC pela linha de comando — criar/trocar workspaces, anotar e concluir tarefas, abrir sessões do Claude (ou shell) num repo ou worktree com uma primeira mensagem, listar o que está aberto. Use quando o usuário (normalmente pelo Anakin, por texto ou voz) pedir para organizar o trabalho no AIC: "cria um workspace", "anota pra eu lembrar", "abre uma sessão com o card X no projeto Y", "o que tenho aberto?".
---

# Operar o AIC (skill do Anakin)

Tudo pelo binário `aic` (no PATH). Os comandos que mudam a tela (`ws new/go`, `session`) pedem ao app aberto e esperam a resposta: a linha `✓ …` confirma; erro sai com código ≠ 0 e a mensagem diz o porquê. Use aspas simples nos textos (`!` e `$` não expandem).

## Ver o estado

```bash
aic ws ls                 # workspaces e nº de terminais
aic sessions              # terminais abertos por workspace (id curto, tipo, nome, pasta)
aic tasks [--all]         # tarefas abertas em árvore: mãe e, embaixo (↳), as subtarefas, com status
aic repos                 # repos conhecidos (nome → pasta), para --repo
aic usage [--days 30]     # consumo de tokens do Claude Code e custo equivalente em API
```

`aic usage` responde "quanto gastei?", "o que mais consome?": chamadas, tokens (entrada, cache write/read, saída), custo por modelo, p50/p90 de contexto por chamada, % no Opus 4.8, top 5 sessões e top projetos. Várias contas: `--config-dir ~/.claude --config-dir ~/.claude-trabalho` (soma e separa por conta).

Todos aceitam `--json` exceto `repos`. Olhe o estado antes de criar algo que talvez já exista.

## Workspaces

```bash
aic ws new 'Pessoal' --go    # cria (e vai pra ele com --go); se já existe, só avisa
aic ws go pess               # vai pro workspace (nome exato ou começo do nome)
```

## Tarefas

```bash
aic add 'comprar presente da Ana @sexta'
aic add 'PR do cálculo de juros #review'   # já nasce em code review
aic done 3f9a            # 4+ caracteres do id
aic add 'rodar a migração @amanha' --pai 3f9a   # subtarefa (tarefa filha) da 3f9a
aic sub 3f9a 'rodar a migração'   # o mesmo que add --pai
aic sub 3f9a                      # lista as subtarefas (n, id próprio, status)
aic sub done 3f9a 2               # conclui a subtarefa 2 (undo reabre, rm apaga)
aic done 7c1e                     # subtarefa tem id próprio: aic done nela também serve
```

- Tarefa nova nasce **fazendo** (aparece no Farol, coluna Fazendo); `#estudo`, `#bloqueado` e `#review` nascem sem estar fazendo, e subtarefa nasce parada. `#estudo` é assunto de estudo: fica na aba Estudo e só entra no Farol enquanto está sendo feito.
- Tarefa é só título e data: `@hoje` `@amanha` `@sexta` `@12/10` `@+3`. Sem `@`, fica sem data. `#tag` vira tag; duas são status: `#bloqueado` (vermelha, travada) e `#review` (em code review, esperando revisão). Não tem vínculo com sessão nem workspace.
- Uma tarefa por chamada; título curto e acionável. Passos de uma mesma entrega viram subtarefas (`aic add … --pai <id>`), não tarefas soltas.
- Subtarefa é tarefa de verdade (data, tags, `#bloqueado`, `#review`), filha de outra; só um nível (filha não tem filha).
- O status da mãe vem das filhas abertas: alguma fazendo → fazendo; todas bloqueadas → bloqueada (motivos das filhas); todas em review/bloqueadas → code review; alguma parada → parada; senão (nenhuma começou) vale o fazendo/parada da própria mãe. Todas concluídas → `all_done`: a mãe não se conclui sozinha, pergunte se é pra rodar `aic done <mãe>`. `aic done` na mãe conclui as filhas abertas junto.
- `aic tasks --json` traz em cada tarefa `parent` (id da mãe, só nas filhas), `status` (`doing`, `paused`, `todo` = nunca começada, que a tela mostra como parada, `review`, `blocked`, `all_done`, `done`; na mãe, o derivado), `subtasks: [feitas, total]` na mãe, `blocked_reasons` e `reason` (motivo do bloqueio; `notes` é a descrição).
- Data sem ano (`@01/12`) fica no ano corrente mesmo se já passou; para outro ano, escreva `@01/12/27`.

## Sessões (terminais)

```bash
aic session --repo api-pagamentos -- 'Corrija o cálculo de juros em boleto (card DEV-142). Leia o CLAUDE.md antes.'
aic session --repo api --branch fix/juros --ws 'Sprint 42' --name 'juros'   # num worktree novo
aic session --cwd ~/notas --shell                                          # um shell
```

- Abre numa sessão nova, no workspace atual ou no `--ws` (criado se não existir), e foca nele.
- `--repo` aceita o nome ou o começo dele (`aic repos`). `--branch` cria um worktree `<repo>.worktrees/<branch>`.
- Tudo depois de `--` é a primeira mensagem do Claude: escreva-a completa (objetivo, card, onde mexer, critério de pronto), porque a sessão nova não vê esta conversa.

## Receitas

- **"Cria um workspace pessoal e abre umas tarefas pra eu lembrar: X, Y e Z"** → `aic ws new 'Pessoal' --go` e um `aic add '…'` por item. Responda com a lista e os ids.
- **"Abre uma sessão com o card DEV-142 no projeto api"** → `aic session --repo api --branch DEV-142-<slug> -- '…'` com o que o usuário disse do card na primeira mensagem (o AIC não busca cards).
- **"O que tenho pra hoje?"** → `aic tasks --json` e filtre por prazo hoje/atrasado; responda em lista curta.
- **"Terminei a tarefa do presente"** → `aic tasks`, ache pelo título, `aic done <id>`. Mais de uma candidata → pergunte qual.

Se `aic` responder que o AIC não está aberto, diga isso ao usuário; não tente abrir a interface.
