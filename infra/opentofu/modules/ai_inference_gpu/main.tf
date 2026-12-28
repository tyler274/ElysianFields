# Optional scale-to-zero NVIDIA L4 (24 GiB VRAM) Cloud Run v2 service.
# Strictly gated at the root module via `count = var.enable_gpu_llm ? 1 : 0`.
resource "google_cloud_run_v2_service" "gpu_llm" {
  provider = google-beta
  project  = var.project_id
  location = var.region
  name     = var.service_name
  ingress  = "INGRESS_TRAFFIC_INTERNAL_ONLY"
  labels   = var.labels

  template {
    service_account                  = var.service_account_email
    timeout                          = "300s"
    max_instance_request_concurrency = 4
    gpu_zonal_redundancy_disabled    = true

    scaling {
      min_instance_count = 0
      max_instance_count = var.max_instance_count
    }

    node_selector {
      accelerator = "nvidia-l4"
    }

    containers {
      image = var.container_image

      ports {
        name           = "http1"
        container_port = 8000
      }

      resources {
        limits = {
          cpu              = "4"
          memory           = "16Gi"
          "nvidia.com/gpu" = "1"
        }
        cpu_idle          = false
        startup_cpu_boost = false
      }

      startup_probe {
        http_get {
          path = "/health"
          port = 8000
        }
        initial_delay_seconds = 15
        period_seconds        = 10
        failure_threshold     = 18
        timeout_seconds       = 5
      }
    }
  }
}

# Restrict invocation strictly to the gateway runtime service account.
# Pair with Direct VPC egress on the gateway service for internal-only routing.
resource "google_cloud_run_v2_service_iam_member" "gateway_invoker" {
  provider = google-beta
  project  = var.project_id
  location = var.region
  name     = google_cloud_run_v2_service.gpu_llm.name
  role     = "roles/run.invoker"
  member   = "serviceAccount:${var.service_account_email}"
}
