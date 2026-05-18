#!/usr/bin/env node
/**
 * Deploy the Sludox Soroban smart contract to Stellar testnet.
 *
 * Usage: node deploy.js [--network testnet|futurenet]
 *
 * Requires:
 *   - STELLAR_SECRET_KEY env var (testnet account secret key)
 *   - Or generates a new keypair if not provided
 */

const { Keypair, rpc: SorobanRpc, TransactionBuilder, Operation, Asset, BASE_FEE, Networks, xdr } = require('@stellar/stellar-sdk');
const fs = require('fs');
const path = require('path');

const NETWORKS = {
  testnet: {
    rpc: 'https://soroban-testnet.stellar.org:443',
    friendbot: 'https://friendbot-testnet.stellar.org',
    passphrase: Networks.TESTNET,
  },
  futurenet: {
    rpc: 'https://rpc-futurenet.stellar.org:443',
    friendbot: 'https://friendbot-futurenet.stellar.org',
    passphrase: Networks.TESTNET, // Futurenet uses same
  },
};

async function main() {
  const network = process.argv[2] === '--network' ? process.argv[3] || 'testnet' : 'testnet';
  const netConfig = NETWORKS[network];
  if (!netConfig) {
    console.error(`Unknown network: ${network}. Use testnet or futurenet.`);
    process.exit(1);
  }

  console.log(`\n🚀 Deploying Sludox contract to Stellar ${network}...\n`);

  // Get or create keypair
  let keypair;
  if (process.env.STELLAR_SECRET_KEY) {
    keypair = Keypair.fromSecret(process.env.STELLAR_SECRET_KEY);
    console.log(`Using existing account: ${keypair.publicKey()}`);
  } else {
    keypair = Keypair.random();
    console.log(`Generated new keypair: ${keypair.publicKey()}`);
    console.log(`Secret: ${keypair.secret()}`);
    console.log('SAVE THIS SECRET KEY to deploy upgrades later.\n');

    // Fund with friendbot
    console.log('Funding account with Friendbot...');
    try {
      const response = await fetch(`${netConfig.friendbot}?addr=${keypair.publicKey()}`);
      const data = await response.json();
      console.log('✅ Account funded!');
    } catch (e) {
      console.error('❌ Failed to fund account via Friendbot:', e.message);
      console.error('Manually fund this address and re-run with STELLAR_SECRET_KEY env var.');
      process.exit(1);
    }
  }

  // Read the compiled WASM
  const wasmPath = path.join(__dirname, 'target', 'wasm32-unknown-unknown', 'release', 'sludox_contract.wasm');
  if (!fs.existsSync(wasmPath)) {
    console.error(`❌ WASM file not found at: ${wasmPath}`);
    console.error('Run `cargo build --target wasm32-unknown-unknown --release` first.');
    process.exit(1);
  }
  const wasmBuffer = fs.readFileSync(wasmPath);
  console.log(`📦 WASM size: ${(wasmBuffer.length / 1024).toFixed(1)} KB`);

  // Connect to Soroban RPC
  const server = new SorobanRpc.Server(netConfig.rpc);
  console.log(`\n🔗 Connected to ${netConfig.rpc}`);

  try {
    // Get account
    const account = await server.getAccount(keypair.publicKey());

    // Step 1: Upload WASM
    console.log('\n📤 Step 1: Uploading contract WASM...');

    const uploadTx = new TransactionBuilder(account, {
      fee: BASE_FEE,
      networkPassphrase: netConfig.passphrase,
    })
      .addOperation(
        Operation.uploadContractWasm({
          wasm: wasmBuffer,
        })
      )
      .setTimeout(300)
      .build();

    uploadTx.sign(keypair);
    let uploadResponse = await server.sendTransaction(uploadTx);
    console.log(`   Upload tx hash: ${uploadResponse.hash}`);
    console.log('   Waiting for confirmation (up to 60s)...');

    // Poll for completion
    let uploadStatus;
    for (let i = 0; i < 60; i++) {
      await new Promise(r => setTimeout(r, 1000));
      uploadStatus = await server.getTransaction(uploadResponse.hash);
      if (uploadStatus.status !== 'NOT_FOUND') break;
    }

    if (!uploadStatus || uploadStatus.status !== 'SUCCESS') {
      console.error('❌ WASM upload failed:', uploadStatus?.status || 'timeout');
      process.exit(1);
    }

    console.log(`   ✅ WASM uploaded successfully!`);

    // Compute WASM hash locally
    const crypto = require('crypto');
    const wasmHash = crypto.createHash('sha256').update(wasmBuffer).digest();
    console.log(`   WASM hash: ${wasmHash.toString('hex')}`);

    // Step 2: Create contract from WASM
    console.log('\n📝 Step 2: Creating contract from WASM...');

    // Create a fresh account for the second transaction
    const account2 = await server.getAccount(keypair.publicKey());

    const salt = crypto.randomBytes(32);
    const deployerAddress = new (require('@stellar/stellar-sdk').Address)(keypair.publicKey());
    const createTx = new TransactionBuilder(account2, {
      fee: BASE_FEE,
      networkPassphrase: netConfig.passphrase,
    })
      .addOperation(
        Operation.createCustomContract({
          address: deployerAddress,
          wasmHash: wasmHash,
          salt: salt,
        })
      )
      .setTimeout(300)
      .build();

    createTx.sign(keypair);
    let createResponse = await server.sendTransaction(createTx);
    console.log(`   Create tx hash: ${createResponse.hash}`);
    console.log('   Waiting for confirmation...');

    await new Promise(r => setTimeout(r, 5000));
    let createStatus = await server.getTransaction(createResponse.hash);

    if (createStatus.status === 'SUCCESS') {
      // The contract ID from createCustomContract is deterministic based on deployer + salt
      const networkId = crypto.createHash('sha256').update(netConfig.passphrase).digest();
      const preimage = Buffer.concat([
        Buffer.from('CREATE_CONTRACT_V2', 'utf-8'),
        keypair.rawPublicKey(),
        networkId,
        salt,
      ]);
      const contractId = crypto.createHash('sha256').update(preimage).digest();
      const contractIdHex = contractId.toString('hex');

      console.log('\n✅✅✅ DEPLOYMENT TRIGGERED! ✅✅✅');
      console.log(`\n📋 Contract Hash: ${contractIdHex}`);
      console.log(`   (derived contract ID)`);
      console.log(`\n📋 Transaction Hash: ${createResponse.hash}`);
      console.log(`\n📋 Add this to your backend .env file once confirmed:`);
      console.log(`   CONTRACT_ID=${createResponse.hash}`);
      console.log(`   (check status: https://stellar.expert/explorer/testnet/tx/${createResponse.hash})`);
      console.log(`\n📋 Deployer public key (save this!):`);
      console.log(`   ${keypair.publicKey()}`);
      console.log(`\n📋 Deployer secret key (save this!):`);
      console.log(`   ${keypair.secret()}`);
    } else {
      console.log('\n❌ Contract creation: status =', createStatus.status);
      if (createStatus.resultXdr) {
        console.log('Result XDR:', createStatus.resultXdr);
      }
    }
  } catch (err) {
    console.error('\n❌ Error:', err.message);
    if (err.response) {
      console.error('Response:', err.response.data);
    }
    process.exit(1);
  }
}

main().catch(console.error);
