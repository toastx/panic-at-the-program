# error[runtime.ProgramFailedToComplete]: Program failed to complete

The program stopped without returning an error code. The error alone does not say
why; the program's last log lines do. Get them first: `err.logs`,
`await err.getLogs(connection)`, or send with `skipPreflight: true` and open the
signature in an explorer.

## How it shows up

    Program failed to complete: Access violation in stack frame 5 at address 0x200005ff8 of size 8
    Program <program id> failed: Program failed to complete

The line before the failure says which cause it is:

| that line says | cause |
|---|---|
| `Access violation in stack frame` | 1, stack overflow |
| `Program log: panicked at` | 2, a panic |
| `Invoked an instruction with data that is too large` | 3, the toolchain |
| `exceeded CUs meter at BPF instruction` | 4, compute |
| `Access violation in … section at address 0x0` | 7, reading memory that is not there |

## Common causes

From 11 Solana Stack Exchange questions with an answer:

1. **Stack overflow** (3)
   The log says `Access violation in stack frame`. Frames are 4 KB; large
   `Accounts` structs overflow them. Box the big accounts:

       pub vault: Box<Account<'info, Vault>>,

   or use `AccountLoader` with `#[account(zero_copy)]` for very large data.

2. **A panic** (2)
   The log says `panicked at <file>:<line>`. An `unwrap()` on `None` is common:
   `ctx.bumps.get("house-vault")` takes the account's field name, not the seed.
   Seeds that land on the curve also panic in `create_program_address`: derive the
   bump with the same program id on both sides.

3. **The toolchain does not match the cluster** (2)
   `Invoked an instruction with data that is too large` with a huge number means
   the program was built with an incompatible CLI. Build with the version the
   cluster runs.

4. **Compute ran out** (1)
   The log says `exceeded CUs meter`. Raise the limit:
   `ComputeBudgetProgram.setComputeUnitLimit({ units: 400_000 })`.

5. **SOL was moved out of a program-owned account with a System transfer** (1)
   Use `sub_lamports` and `add_lamports` on accounts your program owns.

6. **The transaction or its data is too large** (1)
   Long metadata URIs and names push instructions past the limits.

7. **The program read memory that is not there** (1)
   `Access violation in … section at address 0x0` (not a stack frame) is a read
   through a bad pointer or past the end of an account's data: usually an account
   that is not the one the code expects, or one too small for what it reads.
   Check each account's address and size against what the instruction reads.

## Seen on Stack Exchange

https://solana.stackexchange.com/q/4422 · /q/7055 · /q/7719 · /q/2760 · /q/72 ·
/q/7239 · /q/6973 · /q/5101 · /q/8520 · /q/7204 · /q/15382
