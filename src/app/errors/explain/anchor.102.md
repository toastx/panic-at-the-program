# error[anchor.102]: InstructionDidNotDeserialize

The program found the instruction, but its arguments did not decode: the bytes
after the 8-byte discriminator do not fit the handler's argument types.

## How it shows up

    Program log: AnchorError occurred. Error Code: InstructionDidNotDeserialize. Error Number: 102. Error Message: The program could not deserialize the given instruction.
    Program <program id> failed: custom program error: 0x66

## Common causes

From 6 Solana Stack Exchange questions with an answer:

1. **`#[instruction(..)]` does not match the handler's arguments** (4)
   It reads the handler's arguments by position, from the first. Listing them out
   of order, skipping an earlier one, or listing arguments the handler does not
   take makes Anchor decode bytes that are not there:

       pub fn start(ctx: Context<Start>, players: Vec<Pubkey>, timestamp: String) -> Result<()>

       #[instruction(timestamp: String)]                       // wrong
       #[instruction(players: Vec<Pubkey>, timestamp: String)] // right

   You may stop early: list arguments up to the last one you use.

2. **Hand-serialized arguments do not match the types** (1)
   Borsh writes a `String` and a `Vec` with a 4-byte little-endian length first,
   and integers at their exact width. A `u64` written as 4 bytes, or a string
   without its length, fails here.

3. **The deployed program changed its arguments** (1)
   The client was generated from an older IDL. Regenerate it from the program you
   are calling.

## Seen on Stack Exchange

https://solana.stackexchange.com/q/3179 · /q/4174 · /q/7584 · /q/17165 ·
/q/3066 · /q/19014
