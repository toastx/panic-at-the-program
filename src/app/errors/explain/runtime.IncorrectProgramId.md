# error[runtime.IncorrectProgramId]: incorrect program id for instruction

An account is owned by a different program than the instruction expects. Most
often it is raised by the Associated Token program's `GetAccountDataSize` check,
which asks the token program you passed about the mint.

## How it shows up

    Program ATokenGPvbdGVxr1b2hvZbsiqW5xWH25efTNsLJA8knL invoke [1]
    Program log: Create
    Program TokenkegQfeZyiNwAJbNbGKPFXCWuBvf9Ss623VQ5DA invoke [2]
    Program log: Instruction: GetAccountDataSize
    Program log: Error: IncorrectProgramId
    Program TokenkegQfeZyiNwAJbNbGKPFXCWuBvf9Ss623VQ5DA failed: incorrect program id for instruction

The client reports `Error processing Instruction 0: incorrect program id for instruction`.

## Common causes

From 13 Solana Stack Exchange questions with an answer:

1. **The mint is not a mint** (5)
   It was never created, the address is wrong, or the transaction that creates it
   was not confirmed before this one. Create and initialize the mint first, and
   wait for confirmation:

       await sendAndConfirmTransaction(connection, createMintTx, [payer, mint], { commitment: "confirmed" });

2. **Token and Token-2022 are mixed** (5)
   A Token-2022 mint used with `TOKEN_PROGRAM_ID`, or the reverse. Pass the token
   program that owns the mint, everywhere:

       const tokenProgram = (await connection.getAccountInfo(mint)).owner;
       getAssociatedTokenAddressSync(mint, owner, false, tokenProgram);
       createAssociatedTokenAccountInstruction(payer, ata, owner, mint, tokenProgram);

3. **The accounts are in the wrong order** (1)
   A hand-built instruction put another account where the mint belongs.

4. **The program id is not deployed on this cluster** (1)
   Check the id in an explorer for the cluster you are on.

5. **The local validator is older than the client** (1)
   Update `solana-test-validator` to match `@solana/spl-token`.

## Seen on Stack Exchange

https://solana.stackexchange.com/q/7274 · /q/8028 · /q/10085 · /q/14637 ·
/q/22813 · /q/8530 · /q/19375 · /q/19391 · /q/7184 · /q/9616 · /q/3531 · /q/951 · /q/4863
