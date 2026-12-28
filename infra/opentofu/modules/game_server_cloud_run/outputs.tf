output "service_name" {
  description = "Cloud Run v2 service name."
  value       = google_cloud_run_v2_service.gateway.name
}

output "service_uri" {
  description = "HTTPS base URI of the deployed game gateway service."
  value       = google_cloud_run_v2_service.gateway.uri
}

output "effective_max_instance_count" {
  description = "Effective max_instance_count after starter_tier_mode clamping."
  value       = local.effective_max_instances
}

output "request_timeout" {
  description = "Configured Cloud Run WebSocket request timeout."
  value       = google_cloud_run_v2_service.gateway.template[0].timeout
}
