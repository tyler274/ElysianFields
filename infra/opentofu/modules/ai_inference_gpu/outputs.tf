output "service_name" {
  description = "Optional L4 GPU Cloud Run service name."
  value       = google_cloud_run_v2_service.gpu_llm.name
}

output "service_uri" {
  description = "Internal HTTPS URI of the optional L4 GPU LLM service."
  value       = google_cloud_run_v2_service.gpu_llm.uri
}
