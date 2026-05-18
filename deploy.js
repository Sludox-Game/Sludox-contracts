#!/usr/bin/env node
/**
 * Deploy Sludox Soroban contract to Stellar testnet/futurenet.
 * Handles Protocol 26 bug (NOT_FOUND polling) with retries.
 *
 * Usage: node deploy.js [--network testnet|futurenet]
 */

const { Keypair, rpc: SorobanRpc, TransactionBuilder, Operation, BASE_FEE, Networks, Address, Account } = require('@stellar/stellar-sdk');
const crypto = require('crypto');
const fs = require('fs');
const path = require('path');

const NETWORKS = {
  testnet: {
    rpc: 'https://soroban-testnet.stellar.org:443',
    friendbot: 'https://friendbot-testnet.stellar.org',
    passphrase: Networks.TESTNET,
    horizon: 'https://horizon-testnet.stellar.org',
  },
  futurenet: {
    rpc: 'https://rpc-futurenet.stellar.org:443',
    friendbot: 'https://friendbot-futurenet.stellar.org',
    passphrase: 'Test SDF Future Network ; October 2022',
    horizon: 'https://horizon-futurenet.stellar.org',
  },
};

const MAX_RETRIES = 3;
const POLL_INTERVAL_MS = 2000;
const MAX_POLL_ATTEMPTS = 60;

async function getSdkAccount(server, pubKey) {
  const rpcAcc = await server.getAccount(pubKey);
  const seqStr = rpcAcc.sequence.toString();
  return new Account(pubKey, seqStr);
}

async function pollTransaction(server, txHash, netConfig, label) {
  for (let attempt = 0; attempt < MAX_POLL_ATTEMPTS; attempt++) {
    try {
      const status = await server.getTransaction(txHash);
      if (status.status === 'SUCCESS') {
        console.log('   ✅ ' + label + ' confirmed!');
        return status;
      }
      if (status.status === 'FAILED') {
        console.error('   ❌ ' + label + ' failed');
        if (status.resultXdr) console.error('   Result XDR:', status.resultXdr);
        return null;
      }
    } catch (e) {
      // RPC error - just continue polling
    }
    // Also check Horizon
    try {
      const horizonDomain = netConfig.friendbot.includes('futurenet') ? 'horizon-futurenet' : 'horizon-testnet';
      const horizonUrl = 'https://' + horizonDomain + '.stellar.org/transactions/' + txHash;
      const hResp = await fetch(horizonUrl);
      if (hResp.ok) {
        const hData = await hResp.json();
        if (hData.successful === true) {
          console.log('   ✅ ' + label + ' confirmed via Horizon!');
          return { status: 'SUCCESS' };
        }
      }
    } catch (_) {}
    if (attempt % 10 === 0 && attempt > 0) {
      console.log('   ⏳ ' + label + ': waiting (' + (attempt * POLL_INTERVAL_MS / 1000).toFixed(0) + 's)...');
    }
    await new Promise(r => setTimeout(r, POLL_INTERVAL_MS));
  }
  console.error('   ❌ ' + label + ': timed out');
  return null;
}

async function fundAccount(keypair, netConfig) {
  console.log('Funding account with Friendbot...');
  try {
    const resp = await fetch(netConfig.friendbot + '?addr=' + keypair.publicKey());
    const data = await resp.json();
    if (resp.ok) {
      console.log('✅ Account funded!');
    } else {
      console.error('❌ Friendbot error:', data);
      process.exit(1);
    }
  } catch (e) {
    console.error('❌ Friendbot failed:', e.message);
    console.error('Manually fund and re-run with STELLAR_SECRET_KEY');
    process.exit(1);
  }
}

async function deployToNetwork(network) {
  const netConfig = NETWORKS[network];
  if (!netConfig) {
    console.error('Unknown network:', network);
    return null;
  }

  console.log('');
  console.log('🚀 Deploying Sludox contract to Stellar ' + network + '...');
  console.log('');

  let keypair;
  if (process.env.STELLAR_SECRET_KEY) {
    keypair = Keypair.fromSecret(process.env.STELLAR_SECRET_KEY);
    console.log('Using existing account: ' + keypair.publicKey());
  } else {
    keypair = Keypair.random();
    console.log('Generated new keypair: ' + keypair.publicKey());
    console.log('Secret: ' + keypair.secret());
    await fundAccount(keypair, netConfig);
  }

  const wasmPath = path.join(__dirname, 'target', 'wasm32-unknown-unknown', 'release', 'sludox_contract.wasm');
  if (!fs.existsSync(wasmPath)) {
    console.error('❌ WASM not found at: ' + wasmPath);
    return null;
  }
  const wasmBuffer = fs.readFileSync(wasmPath);
  console.log('📦 WASM size: ' + (wasmBuffer.length / 1024).toFixed(1) + ' KB');

  const server = new SorobanRpc.Server(netConfig.rpc, { allowHttp: false });
  console.log('🔗 Connected to ' + netConfig.rpc);

  const wasmHash = crypto.createHash('sha256').update(wasmBuffer).digest();
  console.log('   WASM hash: ' + wasmHash.toString('hex'));

  try {
    const account = await getSdkAccount(server, keypair.publicKey());
    console.log('   Account seq: ' + account.sequenceNumber());

    // Step 1: Upload WASM
    console.log('');
    console.log('📤 Step 1: Uploading contract WASM...');

    const uploadTx = new TransactionBuilder(account, {
      fee: '100000',
      networkPassphrase: netConfig.passphrase,
    })
      .addOperation(Operation.uploadContractWasm({ wasm: wasmBuffer }))
      .setTimeout(300)
      .build();

    uploadTx.sign(keypair);
    const uploadResponse = await server.sendTransaction(uploadTx);
    console.log('   Upload tx hash: ' + uploadResponse.hash);

    console.log('   Waiting for confirmation (Protocol 26 bug handling)...');
    const uploadStatus = await pollTransaction(server, uploadResponse.hash, netConfig, 'WASM upload');

    if (!uploadStatus) {
      // Protocol 26: resubmit
      console.log('   ⚠️  Protocol 26 bug - re-submitting WASM...');
      const freshAccount = await getSdkAccount(server, keypair.publicKey());
      const retryTx = new TransactionBuilder(freshAccount, {
        fee: '100000',
        networkPassphrase: netConfig.passphrase,
      })
        .addOperation(Operation.uploadContractWasm({ wasm: wasmBuffer }))
        .setTimeout(300)
        .build();
      retryTx.sign(keypair);
      const retryResp = await server.sendTransaction(retryTx);
      console.log('   Retry tx hash: ' + retryResp.hash);
      const retryStatus = await pollTransaction(server, retryResp.hash, netConfig, 'WASM upload (retry)');
      if (!retryStatus) {
        console.error('❌ WASM upload failed');
        return null;
      }
    }

    // Step 2: Create contract
    console.log('');
    console.log('📝 Step 2: Creating contract from WASM...');

    const account2 = await getSdkAccount(server, keypair.publicKey());
    const salt = crypto.randomBytes(32);
    const deployerAddress = new Address(keypair.publicKey());

    const createTx = new TransactionBuilder(account2, {
      fee: '100000',
      networkPassphrase: netConfig.passphrase,
    })
      .addOperation(Operation.createCustomContract({
        address: deployerAddress,
        wasmHash: wasmHash,
        salt: salt,
      }))
      .setTimeout(300)
      .build();

    createTx.sign(keypair);
    const createResponse = await server.sendTransaction(createTx);
    console.log('   Create tx hash: ' + createResponse.hash);

    console.log('   Waiting for confirmation...');
    let createStatus = await pollTransaction(server, createResponse.hash, netConfig, 'Contract creation');
    let finalSalt = salt;

    if (!createStatus) {
      // Protocol 26 retry
      console.log('   ⚠️  Protocol 26 bug - re-submitting contract creation...');
      const account3 = await getSdkAccount(server, keypair.publicKey());
      const salt2 = crypto.randomBytes(32);
      finalSalt = salt2;
      const retryCreateTx = new TransactionBuilder(account3, {
        fee: '100000',
        networkPassphrase: netConfig.passphrase,
      })
        .addOperation(Operation.createCustomContract({
          address: deployerAddress,
          wasmHash: wasmHash,
          salt: salt2,
        }))
        .setTimeout(300)
        .build();
      retryCreateTx.sign(keypair);
      const retryCreateResp = await server.sendTransaction(retryCreateTx);
      console.log('   Retry create tx hash: ' + retryCreateResp.hash);
      const retryStatus = await pollTransaction(server, retryCreateResp.hash, netConfig, 'Contract creation (retry)');
      if (!retryStatus) {
        console.error('❌ Contract creation failed');
        return null;
      }
    }

    // Derive Contract ID (matching Stellar's deterministic contract addressing)
    const networkId = crypto.createHash('sha256').update(netConfig.passphrase).digest();
    const rawPubKey = keypair.rawPublicKey();
    const preimage = Buffer.concat([
      Buffer.from('CREATE_CONTRACT_V2', 'utf-8'),
      rawPubKey,
      networkId,
      finalSalt,
    ]);
    const contractIdBytes = crypto.createHash('sha256').update(preimage).digest();
    const contractIdHex = contractIdBytes.toString('hex');

    console.log('');
    console.log('✅✅✅ DEPLOYMENT SUCCESSFUL! ✅✅✅');
    console.log('');
    console.log('📋 Contract ID: ' + contractIdHex);
    console.log('📋 Network: ' + network);
    console.log('📋 Transaction: ' + createResponse.hash);
    console.log('📋 Deployer: ' + keypair.publicKey());
    console.log('📋 Secret: ' + keypair.secret());

    return { contractId: contractIdHex, network: network };
  } catch (err) {
    console.error('');
    console.error('❌ Error:', err.message);
    if (err.response) console.error('Response:', err.response.data);
    return null;
  }
}

async function main() {
  const networkArg = process.argv[2] === '--network' ? process.argv[3] || 'testnet' : 'testnet';
  const supported = ['testnet', 'futurenet'];
  if (!supported.includes(networkArg)) {
    console.error('Unknown network:', networkArg);
    process.exit(1);
  }

  let result = null;
  let network = networkArg;

  // Try primary network with retries
  for (let attempt = 1; attempt <= MAX_RETRIES; attempt++) {
    console.log('');
    console.log('════════════════════════════════');
    console.log('  Attempt ' + attempt + '/' + MAX_RETRIES + ' on ' + network);
    console.log('════════════════════════════════');
    result = await deployToNetwork(network);
    if (result) break;
    if (attempt < MAX_RETRIES) {
      console.log('⏳ Waiting 10s before retry...');
      await new Promise(r => setTimeout(r, 10000));
    }
  }

  // Fallback to futurenet if testnet failed
  if (!result && network === 'testnet') {
    console.log('');
    console.log('⚠️  Testnet failed after ' + MAX_RETRIES + ' attempts (Protocol 26 bug).');
    console.log('➡️  Falling back to Futurenet...');
    network = 'futurenet';

    for (let attempt = 1; attempt <= MAX_RETRIES; attempt++) {
      console.log('');
      console.log('════════════════════════════════');
      console.log('  Attempt ' + attempt + '/' + MAX_RETRIES + ' on ' + network);
      console.log('════════════════════════════════');
      result = await deployToNetwork(network);
      if (result) break;
      if (attempt < MAX_RETRIES) {
        console.log('⏳ Waiting 10s before retry...');
        await new Promise(r => setTimeout(r, 10000));
      }
    }
  }

  if (result) {
    console.log('');
    console.log('════════════════════════════════');
    console.log('   FINAL RESULT');
    console.log('════════════════════════════════');
    console.log('   Network: ' + result.network);
    console.log('   Contract ID: ' + result.contractId);
    console.log('');
    console.log('   Verification command:');
    console.log('   soroban contract invoke --id ' + result.contractId + ' --network ' + result.network + ' -- get_match --match_id 0');
  } else {
    console.error('');
    console.error('❌❌❌ DEPLOYMENT FAILED ON ALL NETWORKS');
    process.exit(1);
  }
}

main().catch(console.error);
