# error[anchor.2006]: ConstraintSeeds

A seeds constraint was violated: the account passed is not the address its
`seeds = [..]` and `bump` derive.

## How it shows up

    Program log: AnchorError caused by account: vault. Error Code: ConstraintSeeds. Error Number: 2006. Error Message: A seeds constraint was violated.
    Program log: Left:
    Program log: <the address passed>
    Program log: Right:
    Program log: <the address the seeds derive>
    Program <program id> failed: custom program error: 0x7d6

The Anchor client throws the same `AnchorError` line. A raw send reports
`Error processing Instruction 0: custom program error: 0x7d6`. When the account's
stored `bump` is what differs, the pair is the two bumps: `Program log: Left: 253`.

## Common causes

From 9 Solana Stack Exchange questions with an answer, by how often each was the fix:

1. **A number seed is encoded differently on the client** (4)
   Rust's `id.to_le_bytes()` is 8 little-endian bytes for a `u64`. The client has
   to produce exactly those bytes:

       #[account(seeds = [b"vault", &id.to_le_bytes()], bump)]

       // wrong: BN's default is big-endian, and the length is whatever fits
       [Buffer.from("vault"), new BN(id).toBuffer()]
       // right: little-endian, 8 bytes, as u64::to_le_bytes
       [Buffer.from("vault"), new BN(id).toArrayLike(Buffer, "le", 8)]

   A `u8` is one byte (`Buffer.from([id])`), a `u32` is 4 (`"le", 4`).

2. **The client passes a different account than the one the seeds name** (2)
   A random keypair where a PDA belongs, or a PDA derived from the wrong user:

       // wrong
       const wallet = Keypair.generate().publicKey;
       // right
       const [wallet] = PublicKey.findProgramAddressSync([Buffer.from("wallet")], program.programId);

3. **A seed comes from `#[instruction(..)]` arguments listed out of order** (2)
   `#[instruction(..)]` reads the handler's arguments by position, from the first.
   To use the second argument, list the first one too:

       pub fn destake(ctx: Context<DeStake>, amount: u64, staker: Pubkey) -> Result<()>

       #[instruction(staker: Pubkey)]               // wrong: reads `amount`'s bytes
       #[instruction(amount: u64, staker: Pubkey)]  // right

4. **A caller re-checks a PDA that belongs to the program it calls** (1)
   Seeds in the caller's `#[account(seeds = ..)]` derive under the caller's program
   id. Take the account as `UncheckedAccount` and let the called program check it.

## How to tell which

Compare the two keys in the log against `findProgramAddressSync` with the seeds you
think are right. If the client's derivation gives `Right`, the client passed a
different account; if it gives `Left`, the program's seeds differ from the client's.

## Seen on Stack Exchange

https://solana.stackexchange.com/q/2694 · /q/16816 · /q/21848 · /q/22365 · /q/5275 ·
/q/19060 · /q/14638 · /q/18988 · /q/17850
