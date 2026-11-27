# error[runtime.PrivilegeEscalation]: Cross-program invocation with unauthorized signer or writable account

A CPI passed an account as a signer, or as writable, when the calling instruction
had no right to: the account was not a signer or not writable in the caller, and
the caller could not sign for it.

## How it shows up

    <account>'s writable privilege escalated
    Program <program id> failed: Cross-program invocation with unauthorized signer or writable account

or `<account>'s signer privilege escalated`. The client reports
`Error processing Instruction 0: Cross-program invocation with unauthorized signer or writable account`.
The line before the failure names the account, and which privilege:
`writable` is cause 2; `signer` is one of the others.

## Common causes

From 16 Solana Stack Exchange questions with an answer:

1. **The client derives a different PDA than the program signs for** (7)
   `invoke_signed` can only sign for the address its seeds derive. If the client
   passed a PDA from other seeds, the signature covers nothing that was passed:

       // program
       let seeds = &[b"escrow", user.key.as_ref(), receiver.key.as_ref(), &[bump]];

       // wrong: one seed
       PublicKey.findProgramAddressSync([Buffer.from("escrow")], programId)
       // right: the same seeds, in the same order
       PublicKey.findProgramAddressSync(
         [Buffer.from("escrow"), user.toBuffer(), receiver.toBuffer()], programId)

   Log both with `msg!("{}", pda)` and compare when in doubt.

2. **The account is not writable on the outer instruction** (3)
   A CPI can only write what the caller was given as writable:

       #[account(mut)]
       pub puppet: SystemAccount<'info>,

3. **The authority the CPI signs with is not the account's authority** (2)
   The mint authority set at `init` (`mint::authority = payer`) differs from the
   PDA you sign the `mint_to` with, or a PDA owns an ATA it should be the delegate of.

4. **A seed is read from an account that is created in the same instruction** (2)
   Constraints run before the handler, so `state.name` is still empty when the
   seeds are checked. Take the value from `#[instruction(name: String)]` instead.

5. **The signer never signed the transaction** (1)
   Pass the keypair: `.signers([keypair])` before `.rpc()`.

6. **SOL was moved out of a program-owned account with a System transfer** (1)
   The System Program can only debit accounts it owns. When your program owns the
   account, move the lamports directly:

       ctx.accounts.vault.sub_lamports(amount)?;
       ctx.accounts.user.add_lamports(amount)?;

## Seen on Stack Exchange

https://solana.stackexchange.com/q/620 · /q/1005 · /q/1261 · /q/2483 · /q/8845 ·
/q/11943 · /q/14662 · /q/1949 · /q/8770 · /q/1996 · /q/16684 · /q/6495 · /q/1504 ·
/q/20173 · /q/1328 · /q/1158
