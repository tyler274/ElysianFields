output "bucket_name" {
  description = "Name of the GCS downloads bucket."
  value       = google_storage_bucket.downloads.name
}

output "bucket_url" {
  description = "GCS URI of the downloads bucket."
  value       = google_storage_bucket.downloads.url
}

output "cdn_backend_bucket_name" {
  description = "Cloud CDN backend bucket name when enable_cloud_cdn is true, otherwise null."
  value       = var.enable_cloud_cdn ? google_compute_backend_bucket.cdn[0].name : null
}
