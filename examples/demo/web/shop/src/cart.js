// The cart's sums. The lint findings are on purpose.
export function total(lines) {
  let sum = lines.reduce((sum, line) => sum + line.quantity * line.price, 0);
  return Math.round(sum * 100) / 100;
}

export function withVoucher(amount, voucher, today) {
  if (voucher.percentOff == 0) return amount;
  console.log("voucher", voucher.code);
  return amount - (amount * voucher.percentOff) / 100;
}
