import ImageIO
import UniformTypeIdentifiers
import XCTest
@testable import Mimir

final class PhotoCoderTests: XCTestCase {
    private func jpeg(_ width: Int, _ height: Int, _ facts: [CFString: Any]) throws -> Data {
        let format = UIGraphicsImageRendererFormat()
        format.scale = 1
        let image = UIGraphicsImageRenderer(size: CGSize(width: width, height: height), format: format).image {
            UIColor.red.setFill()
            $0.fill(CGRect(x: 0, y: 0, width: width, height: height))
        }
        let data = NSMutableData()
        let target = try XCTUnwrap(CGImageDestinationCreateWithData(data, UTType.jpeg.identifier as CFString, 1, nil))
        CGImageDestinationAddImage(target, try XCTUnwrap(image.cgImage), facts as CFDictionary)
        XCTAssertTrue(CGImageDestinationFinalize(target))
        return data as Data
    }

    func testKucultulurYonUygulanirKonumGider() throws {
        let original = try jpeg(3000, 1500, [
            kCGImagePropertyOrientation: 6,
            kCGImagePropertyGPSDictionary: [kCGImagePropertyGPSLatitude: 39.7, kCGImagePropertyGPSLatitudeRef: "N"],
        ])
        let small = try XCTUnwrap(PhotoCoder.shrink(original))
        let source = try XCTUnwrap(CGImageSourceCreateWithData(small as CFData, nil))
        let facts = try XCTUnwrap(CGImageSourceCopyPropertiesAtIndex(source, 0, nil) as? [CFString: Any])
        XCTAssertEqual(facts[kCGImagePropertyPixelWidth] as? Int, 1024)
        XCTAssertEqual(facts[kCGImagePropertyPixelHeight] as? Int, 2048)
        XCTAssertNil(facts[kCGImagePropertyGPSDictionary])
        XCTAssertLessThanOrEqual(small.count, PhotoCoder.maxBytes)
    }

    func testFotografOlmayanAlinmaz() {
        XCTAssertNil(PhotoCoder.shrink(Data("merhaba".utf8)))
    }
}
