const L1CacheLineSize = 64;
const L2CacheLineSize = 64;

const L1Capacity = (32 * 1024) / L1CacheLineSize;
const L2Capacity = (1024 * 1024) / L2CacheLineSize;

const L1ReferenceCost = 4;
const L2ReferenceCost = 9;
const MainReferenceCost = 212;

const LoopBaseCost = 23;

function FastCost(iter) {
  return MainReferenceCost * 2;
}

function SlowCost(iter) {
  const distance = iter;
  if (distance < L1Capacity) {
    return L1ReferenceCost;
  } else if (distance < L2Capacity) {
    return L2ReferenceCost;
  } else {
    return MainReferenceCost;
  }
}

function GetCost(len) {
  let cost = 0;
  for (let iter = 1; iter <= len / 2; iter += 1) {
    cost += FastCost(iter);
    cost += SlowCost(iter);
    cost += LoopBaseCost;
  }
  return cost;
}

const realValues = {
  128: 75262,
  256: 82194,
  512: 110278,
  1024: 225440,
  2048: 441487,
  4096: 862827,
  8192: 697910,
  16384: 2362162,
  32768: 6442747,
  65536: 13679070,
  131072: 30120620,
  262144: 62090815,
  524288: 123421260,
  1048576: 247387384,
};

console.log("|     len | ideal model | real value |   error |");
console.log("|---------|-------------|------------|---------|");
for (const len of Object.keys(realValues).map(Number)) {
  const ideal = GetCost(len);
  const real = realValues[len];
  const error = (((real - ideal) / real) * 100).toFixed(2);
  console.log(
    `| ${len.toString().padStart(7)} | ${ideal.toString().padStart(11)} | ${real.toString().padStart(10)} | ${error.padStart(6)}% |`,
  );
}
