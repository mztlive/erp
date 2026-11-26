import { contractExportQuery } from "./list"
import type { ContractsUrlState } from "../lib/contracts-url-state"
import { transferCsv } from "@/lib/data-transfer"

export const createContractExportJob = (query: ContractsUrlState) =>
    transferCsv("contracts", contractExportQuery(query))
