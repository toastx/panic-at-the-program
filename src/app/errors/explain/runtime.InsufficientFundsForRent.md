# error[runtime.InsufficientFundsForRent]: Transaction results in an account (N) with insufficient funds for rent

The transaction would leave an account holding some lamports, but fewer than its
rent-exempt minimum. An account may hold zero, or at least the minimum; nothing
in between. The error names the account by its index in the transaction's
account list.

## How it shows up

    Transaction simulation failed: Transaction results in an account (2) with insufficient funds for rent

A transaction-level error: no program logs it, and there is no `Program … failed`
line. The number is the account's index in the transaction.

## Common causes

From 7 Solana Stack Exchange questions with an answer:

1. **Draining a wallet left dust behind** (3)
   To empty an account, send everything except the fee, so it ends at zero:

       const fee = (await connection.getFeeForMessage(tx.compileMessage())).value;
       const amount = (await connection.getBalance(from)) - fee;

   Priority-fee instructions added by wallets raise the fee; compute it on the
   final transaction.

2. **The first transfer to a new address is below the minimum** (2)
   A new system account needs at least the minimum for 0 bytes:
   `solana rent 0` says 0.00089088 SOL (890880 lamports).

3. **The payer cannot cover the fee and the rent** (2)
   Top it up, or create fewer accounts in one transaction.

## How to tell which

`Transaction results in an account (N)`: N is the index into the transaction's
account keys. Account 0 is the fee payer.

## Seen on Stack Exchange

https://solana.stackexchange.com/q/4038 · /q/13455 · /q/23014 · /q/5698 ·
/q/11815 · /q/14264 · /q/6775
