import raw from './generated/demo.json';
import { decodeDashboardDemo } from '../dashboard-contract';
export const demo = decodeDashboardDemo(raw);
export const money = (n:number|null,usd=true) => n===null?'Unknown':new Intl.NumberFormat('en-US',usd?{style:'currency',currency:'USD',maximumFractionDigits:8}:{maximumFractionDigits:8}).format(n);
