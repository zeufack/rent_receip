import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";

import { api, type IssueRequest, type SettingsUpdate, type TenantData } from "./api";

export const keys = {
  settings: ["settings"] as const,
  tenants: ["tenants"] as const,
  receipts: ["receipts"] as const,
};

export const useSettings = () => useQuery({ queryKey: keys.settings, queryFn: api.settings });
export const useTenants = () => useQuery({ queryKey: keys.tenants, queryFn: api.tenants });
export const useReceipts = () => useQuery({ queryKey: keys.receipts, queryFn: api.receipts });

export function useSaveSettings() {
  const client = useQueryClient();
  return useMutation({
    mutationFn: (update: SettingsUpdate) => api.saveSettings(update),
    onSuccess: (settings) => client.setQueryData(keys.settings, settings),
  });
}

export function useSaveTenant() {
  const client = useQueryClient();
  return useMutation({
    mutationFn: ({ id, data }: { id?: number; data: TenantData }) =>
      id === undefined ? api.createTenant(data) : api.updateTenant(id, data),
    onSuccess: () => client.invalidateQueries({ queryKey: keys.tenants }),
  });
}

export function useDeleteTenant() {
  const client = useQueryClient();
  return useMutation({
    mutationFn: (id: number) => api.deleteTenant(id),
    onSuccess: () => {
      void client.invalidateQueries({ queryKey: keys.tenants });
      // Receipts of a deleted tenant lose their tenant link.
      void client.invalidateQueries({ queryKey: keys.receipts });
    },
  });
}

export function useIssue() {
  const client = useQueryClient();
  return useMutation({
    mutationFn: (request: IssueRequest) => api.issue(request),
    onSuccess: () => {
      void client.invalidateQueries({ queryKey: keys.receipts });
      // The receipt counter moved.
      void client.invalidateQueries({ queryKey: keys.settings });
    },
  });
}
