# error[runtime.MissingAccount]: An account required by the instruction is missing

A CPI referenced an account that was not passed to the calling instruction. Every
account a program touches, including the program it calls, has to be in the
outer instruction's account list.

## How it shows up

    Instruction references an unknown account <account>
    Program <program id> failed: An account required by the instruction is missing

or `Unknown program <program id>` when the missing account is the program being
called, cause 1 or 2. The client reports
`Error processing Instruction 0: An account required by the instruction is missing`.

## Common causes

From 13 Solana Stack Exchange questions with an answer:

1. **The program being called is not in the accounts** (3)
   Calling `mpl_token_metadata::ID` or any program by a hardcoded id is not enough;
   pass it in:

       pub token_metadata_program: Program<'info, Metadata>,

2. **The System Program is missing, or another account sits in its slot** (3)
   Creating an account needs the System Program in the CPI's accounts, after the
   payer and the new account:

       invoke_signed(&ix, &[payer.clone(), new_account.clone(), system_program.clone()], seeds)

3. **An account is there but it is the wrong one** (3)
   An ATA derived for the wrong owner or token program is a different address, so
   the account the CPI needs is still missing. For Token-2022:

       getAssociatedTokenAddressSync(mint, owner, true, TOKEN_2022_PROGRAM_ID)

4. **Anchor 0.30's account resolution picked a different account** (2)
   `.accounts({..})` derives the accounts it can resolve from the IDL, which may not
   be the ones you meant. `.accountsStrict({..})` takes every account from you.

5. **A transfer target was hardcoded instead of passed** (1)
   Even a fixed recipient has to be an account in the instruction.

6. **A PDA authority CPI used `CpiContext::new`** (1)
   Signing for a PDA needs `CpiContext::new_with_signer(program, accounts, signer_seeds)`.

## Seen on Stack Exchange

https://solana.stackexchange.com/q/331 · /q/5601 · /q/4585 · /q/9439 · /q/12389 ·
/q/13916 · /q/2407 · /q/3534 · /q/9334 · /q/2816 · /q/16652 · /q/7447 · /q/8575
